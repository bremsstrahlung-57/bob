use super::*;
use std::{collections::HashMap, sync::Arc};

type Image = Option<Arc<RenderImage>>;
pub(super) struct Previews {
    images: HashMap<PathBuf, Image>,
    requests: async_channel::Sender<(u64, Vec<PathBuf>)>,
}

impl Previews {
    pub fn new(cx: &mut Context<Browser>) -> Self {
        let (requests, work) = async_channel::bounded::<(u64, Vec<PathBuf>)>(1);
        let (results, ready) = async_channel::bounded(4);
        // fixed: keep shell decoding off the UI and sorting executors, even for animated files.
        std::thread::spawn(move || {
            _ = shell::apartment(|| {
                while let Ok((generation, paths)) = work.recv_blocking() {
                    for path in paths {
                        if !work.is_empty() {
                            break;
                        }
                        let image = shell::thumbnail(&path)
                            .map(|frame| Arc::new(RenderImage::new(vec![frame])));
                        if results.send_blocking((generation, path, image)).is_err() {
                            return Ok(());
                        }
                    }
                }
                Ok(())
            });
        });
        cx.spawn(async move |view, cx| {
            while let Ok((generation, path, image)) = ready.recv().await {
                if view
                    .update(cx, |this, cx| {
                        if this.generation == generation && this.previews.images.len() < 512 {
                            if let std::collections::hash_map::Entry::Vacant(slot) =
                                this.previews.images.entry(path)
                            {
                                slot.insert(image);
                                cx.notify();
                            }
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            requests,
            images: Default::default(),
        }
    }

    pub fn clear(&mut self, cx: &mut App) {
        _ = self.requests.force_send((0, vec![]));
        let old = std::mem::take(&mut self.images);
        // fixed: the active window is back in the app after input dispatch.
        cx.defer(move |cx| {
            for image in old.into_values().flatten() {
                cx.drop_image(image, None);
            }
        });
    }
    pub fn get(&self, path: &PathBuf) -> Image {
        self.images.get(path).cloned().flatten()
    }
    pub fn request(&mut self, generation: u64, paths: Vec<PathBuf>, window: &mut Window) {
        if self.images.len() + paths.len() > 512 {
            let keep: std::collections::HashSet<_> = paths.iter().collect();
            self.images.retain(|path, image| {
                if keep.contains(path) {
                    return true;
                }
                if let Some(im) = image.take() {
                    _ = window.drop_image(im);
                }
                false
            });
        }
        let missing: Vec<_> = paths
            .into_iter()
            .filter(|p| !self.images.contains_key(p))
            .take(512)
            .collect();
        if !missing.is_empty() {
            _ = self.requests.force_send((generation, missing));
        }
    }
}
