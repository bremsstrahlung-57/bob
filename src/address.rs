use super::*;
use std::path::{MAIN_SEPARATOR, Path};

#[derive(Default)]
pub(super) struct Address {
    base: Option<PathBuf>,
    rows: bob_model::Rows,
    hits: Vec<usize>,
    cursor: Option<usize>,
    moved: bool,
    scroll: UniformListScrollHandle,
    task: Option<Task<()>>,
    status: String,
}

fn split(folder: &Path, text: &str) -> (PathBuf, String) {
    let index = text.rfind(std::path::is_separator).map_or(0, |i| i + 1);
    (folder.join(&text[..index]), text[index..].to_lowercase())
}

fn directory_text(path: &Path) -> String {
    let mut text = path.display().to_string();
    if !text.ends_with(std::path::is_separator) {
        text.push(MAIN_SEPARATOR);
    }
    text
}

impl Browser {
    pub(super) fn start_address(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.mode = Mode::Go;
        let text = directory_text(&self.folder);
        self.input.update(cx, |field, cx| {
            field.set_value(text, w, cx);
            field.focus(w, cx);
        });
        self.suggest(cx);
        cx.notify();
    }

    pub(super) fn suggest(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value();
        let (base, query) = split(&self.folder, &text);
        let searching = !query.is_empty();
        let current = base == self.folder;
        let source = if current {
            Some(self.rows.clone())
        } else if self.address.base.as_ref() == Some(&base) {
            Some(self.address.rows.clone())
        } else {
            None
        };
        let loaded = source.is_some();
        let hidden = self.hidden;
        let backend = self.backend;
        self.address = Address {
            base: loaded.then(|| base.clone()),
            rows: source.clone().unwrap_or_default(),
            status: "Looking up items…".into(),
            ..Default::default()
        };
        self.address.task = Some(cx.spawn(async move |view, cx| {
            if !loaded {
                Timer::after(std::time::Duration::from_millis(120)).await;
            }
            let (tx, rx) = async_channel::bounded(1);
            cx.background_executor()
                .spawn(async move {
                    let result = (|| -> io::Result<_> {
                        let rows = if let Some(rows) = source {
                            rows
                        } else {
                            let mut result = Default::default();
                            bob_model::stream(
                                backend,
                                &base,
                                |rows, done| {
                                    if done {
                                        result = rows;
                                    }
                                    true
                                },
                                || tx.is_closed(),
                            )?;
                            result
                        };
                        let hits = rows
                            .filter(&Repo::default(), &query, hidden, false, || tx.is_closed())
                            .unwrap_or_default();
                        Ok((base, rows, hits))
                    })();
                    _ = tx.send_blocking(result);
                })
                .detach();
            let Ok(result) = rx.recv().await else { return };
            _ = view.update(cx, |this, cx| {
                if this.mode != Mode::Go || this.input.read(cx).value() != text {
                    return;
                }
                let a = &mut this.address;
                match result {
                    Ok((base, rows, hits)) => {
                        a.base = Some(base);
                        a.cursor = (searching && !hits.is_empty()).then_some(0);
                        a.rows = rows;
                        a.hits = hits;
                        a.status = "No matching items".into();
                    }
                    Err(e) => a.status = e.to_string(),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn finish_address(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.address = Address::default();
        self.mode = Mode::Browse;
        self.focus.focus(w);
        self.refresh_if_pending(cx);
        cx.notify();
    }

    fn use_address(&mut self, index: usize, expand: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(&id) = self.address.hits.get(index) else {
            return;
        };
        let item = self.address.rows.entry(id);
        if expand {
            let text = if item.dir {
                directory_text(&item.path)
            } else {
                item.path.display().to_string()
            };
            self.input
                .update(cx, |field, cx| field.set_value(text, w, cx));
            self.suggest(cx);
            return;
        }
        self.finish_address(w, cx);
        if item.dir {
            self.navigate(item.path, cx)
        } else {
            self.open_file(item.path, cx)
        }
    }

    pub(super) fn submit_address(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value();
        if text.is_empty() {
            return;
        }
        let path = self.folder.join(text.as_ref());
        let selected = self.address.cursor;
        if self.address.moved
            && let Some(i) = selected
        {
            self.use_address(i, false, w, cx);
            return;
        }
        let fallback = selected.map(|i| self.address.rows.entry(self.address.hits[i]));
        self.finish_address(w, cx);
        let generation = self.generation;
        let check = cx.background_executor().spawn(async move {
            match fs::metadata(&path) {
                Ok(meta) => Ok((path, meta.is_dir())),
                Err(e) if e.kind() == io::ErrorKind::NotFound && fallback.is_some() => {
                    let item = fallback.unwrap();
                    Ok((item.path, item.dir))
                }
                Err(e) => Err(e),
            }
        });
        cx.spawn(async move |view, cx| {
            let result = check.await;
            _ = view.update(cx, |this, cx| {
                if this.generation != generation || this.mode != Mode::Browse {
                    return;
                }
                match result {
                    Ok((path, true)) => this.navigate(path, cx),
                    Ok((path, false)) => this.open_file(path, cx),
                    Err(e) => this.message = e.to_string(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn address_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode != Mode::Go {
            return;
        }
        let key = event.keystroke.key.as_str();
        let a = &mut self.address;
        let len = a.hits.len();
        let selected = a.cursor.unwrap_or(0);
        match key {
            "up" | "down" if len > 0 => {
                let i = if key == "up" {
                    (a.cursor.unwrap_or(0) + len - 1) % len
                } else {
                    a.cursor.map_or(0, |i| (i + 1) % len)
                };
                a.cursor = Some(i);
                a.moved = true;
                a.scroll.scroll_to_item(i, ScrollStrategy::Center);
                cx.notify();
            }
            "tab" if len > 0 => self.use_address(selected, true, w, cx),
            "enter" => self.submit_address(w, cx),
            "escape" => self.finish_address(w, cx),
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
    }

    pub(super) fn suggestions(&self, window: &Window, cx: &Context<Self>) -> Div {
        let p = self.prefs.palette();
        let count = self.address.hits.len();
        let height = (count.max(1) as f32 * 28.)
            .min((f32::from(window.viewport_size().height) - 130.).clamp(28., 448.));
        let list = uniform_list(
            "address-matches",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|i| {
                        let item = this.address.rows.entry(this.address.hits[i]);
                        row()
                            .id(("match", i))
                            .h(px(28.))
                            .px_2()
                            .gap_2()
                            .rounded_sm()
                            .cursor_pointer()
                            .when(this.address.cursor == Some(i), |b| {
                                b.bg(rgb(p.selected)).text_color(rgb(p.gold))
                            })
                            .hover(|b| b.bg(rgb(p.hover)))
                            .child(
                                Icon::new(if item.dir { I::Folder } else { I::File })
                                    .small()
                                    .text_color(rgb(if item.dir { p.gold } else { p.dim })),
                            )
                            .child(div().truncate().child(item.name))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, w, cx| {
                                    cx.stop_propagation();
                                    this.use_address(i, false, w, cx);
                                }),
                            )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(self.address.scroll.clone())
        .size_full();
        div()
            .absolute()
            .top(px(72.))
            .left(px(146.))
            .right(px(72.))
            .occlude()
            .bg(rgb(p.panel))
            .rounded_md()
            .border_1()
            .border_color(rgb(p.selected))
            .shadow_lg()
            .p_1()
            .child(
                div()
                    .relative()
                    .h(px(height))
                    .when(count > 0, |b| {
                        b.child(list)
                            .child(gpui_component::scroll::Scrollbar::vertical(
                                &self.address.scroll,
                            ))
                    })
                    .when(count == 0, |b| {
                        b.px_2()
                            .text_color(rgb(p.dim))
                            .child(self.address.status.clone())
                    }),
            )
            .child(
                row()
                    .h(px(26.))
                    .px_2()
                    .text_xs()
                    .text_color(rgb(p.dim))
                    .child(
                        div()
                            .truncate()
                            .child("↑ ↓  Select    Enter  Open    Tab  Complete    Esc  Cancel"),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    use super::{AppContext, Application, Browser, KeyDownEvent, Keystroke, Mode, Root, Timer, fs};
    use super::{directory_text, split};

    #[test]
    fn path_parts() {
        let cwd = std::env::current_dir().unwrap();
        assert_eq!(
            split(&cwd, &directory_text(&cwd)),
            (cwd.clone(), String::new())
        );
        assert_eq!(split(&cwd, "ÉtÉ"), (cwd.clone(), "été".into()));
        assert_eq!(
            split(&cwd, "Some Folder/Foo"),
            (cwd.join("Some Folder"), "foo".into())
        );
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "opens a GPUI window"]
    fn address_in_window() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let root = std::env::temp_dir().join(format!("bob-address-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let sub = root.join("Summer Photos");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("trip.md"), "").unwrap();
        fs::write(root.join("note.md"), "").unwrap();
        let path = root.clone();
        let passed = Arc::new(AtomicBool::new(false));
        let result = passed.clone();
        Application::new()
            .with_assets(gpui_component_assets::Assets)
            .run(move |cx| {
                gpui_component::init(cx);
                cx.open_window(Default::default(), move |w, cx| {
                    let browser = cx.new(|cx| {
                        Browser::new(
                            w,
                            cx,
                            path.clone(),
                            path.clone(),
                            bob_fs_backend::default_backend(),
                        )
                    });
                    let mut step = 0;
                    w.observe(&browser, cx, move |view, w, cx| {
                        let b = view.read(cx);
                        if b.loading {
                            return;
                        }
                        let event = |key: &str| KeyDownEvent {
                            keystroke: Keystroke::parse(key).unwrap(),
                            is_held: false,
                        };
                        match step {
                            0 => {
                                step = 1;
                                view.update(cx, |b, cx| b.command("go", w, cx));
                            }
                            1 if b.address.hits.len() == 2 => {
                                step = 2;
                                view.update(cx, |b, cx| {
                                    b.input
                                        .update(cx, |field, cx| field.set_value("PHO", w, cx));
                                });
                            }
                            2 if b.address.hits.len() == 1 && b.address.cursor == Some(0) => {
                                step = 3;
                                view.update(cx, |b, cx| b.address_key(&event("tab"), w, cx));
                            }
                            3 if b.address.hits.len() == 1
                                && b.address.rows.entry(b.address.hits[0]).name == "trip.md" =>
                            {
                                step = 4;
                                view.update(cx, |b, cx| {
                                    b.address_key(&event("escape"), w, cx);
                                    if b.folder != path || b.mode != Mode::Browse {
                                        cx.quit();
                                        return;
                                    }
                                    b.command("go", w, cx);
                                    b.input
                                        .update(cx, |field, cx| field.set_value("PHO", w, cx));
                                });
                            }
                            4 if b.address.hits.len() == 1 => {
                                step = 5;
                                view.update(cx, |b, cx| {
                                    b.address_key(&event("down"), w, cx);
                                    b.address_key(&event("enter"), w, cx);
                                });
                            }
                            5 if b.folder == sub && b.mode == Mode::Browse => {
                                result.store(true, Ordering::Relaxed);
                                cx.quit();
                            }
                            _ => {}
                        }
                    })
                    .detach();
                    cx.spawn(async move |cx| {
                        Timer::after(std::time::Duration::from_secs(15)).await;
                        _ = cx.update(|cx| cx.quit());
                    })
                    .detach();
                    cx.new(|cx| Root::new(browser, w, cx))
                })
                .unwrap();
            });
        fs::remove_file(root.join("note.md")).unwrap();
        fs::remove_file(root.join("Summer Photos/trip.md")).unwrap();
        fs::remove_dir(root.join("Summer Photos")).unwrap();
        fs::remove_dir(root).unwrap();
        assert!(passed.load(Ordering::Relaxed));
    }
}
