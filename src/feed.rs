use super::*;
use bob_model::{Rows, Sort};
use bob_watch::{Cancel, Change};
use std::sync::{Arc, atomic::Ordering::Relaxed};

enum Update {
    Watching(Cancel),
    Unavailable(String),
    Snapshot(Rows, bool),
    Failed(String),
    Changed,
}

fn read(backend: &dyn bob_fs_backend::Backend, folder: PathBuf, tx: async_channel::Sender<Update>) {
    let watcher = match bob_watch::subscribe(&folder) {
        Ok((watch, cancel)) => {
            if tx.send_blocking(Update::Watching(cancel)).is_err() {
                return;
            }
            Some(watch)
        }
        Err(error) => {
            if tx
                .send_blocking(Update::Unavailable(error.to_string()))
                .is_err()
            {
                return;
            }
            None
        }
    };
    if let Err(error) = bob_model::stream(
        backend,
        &folder,
        |rows, done| tx.send_blocking(Update::Snapshot(rows, done)).is_ok(),
        || tx.is_closed(),
    ) {
        let _ = tx.send_blocking(Update::Failed(error.to_string()));
        return;
    }
    if let Some(watch) = watcher
        && !tx.is_closed()
        && watch.next_change() != Change::Stop
    {
        let _ = tx.send_blocking(Update::Changed);
    }
}

impl Browser {
    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        self.scan_folder(false, cx);
    }

    pub(super) fn scan_folder(&mut self, mut record_visit: bool, cx: &mut Context<Self>) {
        self.generation += 1;
        let id = self.generation;
        self.loading = true;
        self.ordering = false;
        #[cfg(windows)]
        self.previews.clear(cx);
        self.pending_refresh = false;
        self.feed = None;
        self.order_id.fetch_add(1, Relaxed);
        let old = (
            std::mem::take(&mut self.rows),
            std::mem::take(&mut self.repo),
            std::mem::take(&mut self.visible),
            std::mem::take(&mut self.selected),
        );
        self.anchor = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        let backend = self.backend;
        let folder = self.folder.clone();
        let (tx, rx) = async_channel::bounded(2);
        cx.background_executor()
            .spawn(async move {
                drop(old);
                std::thread::spawn(move || read(backend, folder, tx));
            })
            .detach();
        self.feed = Some(cx.spawn(async move |view, cx| {
            let mut _cancel = None;
            while let Ok(update) = rx.recv().await {
                if matches!(update, Update::Changed) {
                    // fixed: let the final sort reach the screen before another scan replaces it.
                    Timer::after(std::time::Duration::from_millis(350)).await;
                }
                if let Update::Watching(cancel) = update {
                    _cancel = Some(cancel);
                    continue;
                }
                if view
                    .update(cx, |this, cx| {
                        if this.generation != id {
                            return false;
                        }
                        match update {
                            Update::Snapshot(rows, done) => {
                                if record_visit {
                                    record_visit = false;
                                    this.remember(this.folder.clone(), true, cx);
                                }
                                this.rows = rows;
                                this.loading = !done;
                                if this.mode == Mode::Go {
                                    this.suggest(cx);
                                }
                                this.reorder(cx);
                            }
                            Update::Failed(error) => {
                                this.loading = false;
                                this.message = error;
                            }
                            Update::Unavailable(error) => {
                                this.message = format!("Auto-refresh unavailable · {error}")
                            }
                            Update::Changed => {
                                this.pending_refresh = true;
                                this.refresh_if_pending(cx);
                            }
                            Update::Watching(_) => unreachable!(),
                        }
                        cx.notify();
                        true
                    })
                    .ok()
                    != Some(true)
                {
                    break;
                }
            }
        }));
        let path = self.folder.clone();
        self.git_status = Some(cx.spawn(async move |view, cx| {
            // fixed: skip Git processes for folders passed through during rapid navigation.
            Timer::after(std::time::Duration::from_millis(150)).await;
            let result = cx
                .background_executor()
                .spawn(async move { bob_fs_backend::status(&path) })
                .await;
            _ = view.update(cx, |this, cx| {
                if this.generation != id {
                    return;
                }
                this.repo = Arc::new(result.unwrap_or_else(|error| Repo {
                    branch: format!("Git unavailable · {error}"),
                    ..Repo::default()
                }));
                if this.changed || this.sort == Sort::Git {
                    this.reorder(cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub(super) fn filter(&mut self, cx: &mut Context<Self>) {
        self.selected.clear();
        self.anchor = None;
        self.visible.clear();
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.reorder(cx);
    }

    pub(super) fn reorder(&mut self, cx: &mut Context<Self>) {
        self.ordering = true;
        self.order_id.fetch_add(1, Relaxed);
        let generation = self.order_id.clone();
        let id = generation.load(Relaxed);
        let (rows, repo, query) = (self.rows.clone(), self.repo.clone(), self.query.clone());
        let (sort, descending, hidden, changed) =
            (self.sort, self.descending, self.hidden, self.changed);
        let order = cx.background_executor().spawn(async move {
            rows.order_until(&repo, &query, (hidden, changed), sort, descending, || {
                generation.load(Relaxed) != id
            })
        });
        cx.spawn(async move |view, cx| {
            let Some((visible, positions)) = order.await else {
                return;
            };
            _ = view.update(cx, |this, cx| {
                if this.order_id.load(Relaxed) != id {
                    return;
                }
                let position = |i: usize| {
                    positions
                        .get(this.visible[i])
                        .copied()
                        .filter(|&v| v != usize::MAX)
                };
                this.selected = this.selected.iter().copied().filter_map(position).collect();
                this.anchor = this.anchor.and_then(position);
                this.visible = visible;
                this.ordering = false;
                if this.pending_refresh {
                    let generation = this.generation;
                    cx.spawn(async move |view, cx| {
                        Timer::after(std::time::Duration::from_millis(350)).await;
                        _ = view.update(cx, |this, cx| {
                            if this.generation == generation {
                                this.refresh_if_pending(cx);
                            }
                        });
                    })
                    .detach();
                }
                if let Some(i) = this.anchor {
                    this.scroll
                        .scroll_to_item(i / this.columns, ScrollStrategy::Center);
                }
                cx.notify();
            });
        })
        .detach();
    }
}
