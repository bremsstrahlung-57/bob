use super::*;
use bob_jobs::bin::{self, Action, Deleted};
use gpui_component::tooltip::Tooltip;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Default, PartialEq)]
enum Column {
    Name,
    Location,
    #[default]
    Deleted,
    Size,
}

pub(super) struct Bin {
    input: Entity<InputState>,
    rows: Vec<Deleted>,
    visible: Vec<usize>,
    selected: BTreeSet<usize>,
    anchor: Option<usize>,
    column: Column,
    descending: bool,
    scroll: UniformListScrollHandle,
    loading: Option<Task<()>>,
    confirm: Option<Action>,
    status: String,
}

impl Bin {
    fn filter(&mut self, cx: &App) {
        self.confirm = None;
        self.selected.clear();
        self.anchor = None;
        let query = self.input.read(cx).value().to_lowercase();
        self.visible = (0..self.rows.len())
            .filter(|&i| {
                let r = &self.rows[i];
                query.is_empty()
                    || r.name.to_lowercase().contains(&query)
                    || r.location.to_lowercase().contains(&query)
            })
            .collect();
        self.order();
    }

    fn order(&mut self) {
        self.anchor = None;
        self.confirm = None;
        let rows = &self.rows;
        match self.column {
            Column::Name => self
                .visible
                .sort_by_cached_key(|&i| rows[i].name.to_lowercase()),
            Column::Location => self
                .visible
                .sort_by_cached_key(|&i| rows[i].location.to_lowercase()),
            Column::Deleted => self.visible.sort_by_key(|&i| rows[i].deleted()),
            Column::Size => self.visible.sort_by_key(|&i| rows[i].bytes()),
        }
        if self.descending {
            self.visible.reverse();
        }
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    fn select(&mut self, i: usize, shift: bool, toggle: bool) {
        let Some(&id) = self.visible.get(i) else {
            return;
        };
        self.confirm = None;
        if !toggle {
            self.selected.clear();
        }
        if shift {
            let start = self.anchor.unwrap_or(i);
            self.selected
                .extend(&self.visible[i.min(start)..=i.max(start)]);
        } else {
            if !self.selected.insert(id) {
                self.selected.remove(&id);
            }
            self.anchor = Some(i);
        }
    }

    fn targets(&self, action: Action) -> Vec<Deleted> {
        if action == Action::Empty {
            self.rows.clone()
        } else {
            self.selected
                .iter()
                .map(|&i| self.rows[i].clone())
                .collect()
        }
    }
}

// fixed: GPUI pool threads already use a COM mode incompatible with the Windows trash library.
async fn shell_worker<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    let (tx, rx) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("Recycle Bin".into())
        .spawn(move || {
            _ = tx.send_blocking(work());
        })?;
    rx.recv()
        .await
        .map_err(|_| io::Error::other("Recycle Bin worker stopped unexpectedly"))?
}

impl Browser {
    pub(super) fn open_bin(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(w);
        self.picker = false;
        if self.bin.is_none() {
            let input =
                cx.new(|cx| InputState::new(w, cx).placeholder("Filter names or locations…"));
            cx.subscribe(&input, |this, field, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change)
                    && let Some(b) = this.bin.as_mut()
                    && b.input == field
                {
                    b.filter(cx);
                    cx.notify();
                }
            })
            .detach();
            self.bin = Some(Bin {
                input,
                rows: vec![],
                visible: vec![],
                selected: BTreeSet::new(),
                anchor: None,
                column: Column::Deleted,
                descending: true,
                scroll: Default::default(),
                loading: None,
                confirm: None,
                status: String::new(),
            });
        }
        self.load_bin(cx);
    }

    pub(super) fn load_bin(&mut self, cx: &mut Context<Self>) {
        let Some(b) = self.bin.as_mut() else { return };
        b.confirm = None;
        b.rows.clear();
        b.filter(cx);
        let identity = b.input.clone();
        b.loading = Some(cx.spawn(async move |view, cx| {
            let result = shell_worker(bin::list).await;
            _ = view.update(cx, |this, cx| {
                let Some(b) = this.bin.as_mut().filter(|b| b.input == identity) else {
                    return;
                };
                b.loading = None;
                match result {
                    Ok(rows) => b.rows = rows,
                    Err(e) => b.status = format!("Cannot read Recycle Bin · {e}"),
                }
                b.filter(cx);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn run_bin(&mut self, action: Action, cx: &mut Context<Self>) {
        let Some(b) = self.bin.as_mut() else { return };
        if self.bin_busy || b.loading.is_some() {
            return;
        }
        let items = b.targets(action);
        if items.is_empty() {
            return;
        }
        self.bin_busy = true;
        let count = items.len();
        cx.spawn(async move |view, cx| {
            let result = shell_worker(move || bin::apply(items, action)).await;
            _ = view.update(cx, |this, cx| {
                this.bin_busy = false;
                let status = match result {
                    Err(e) => e.to_string(),
                    Ok(()) if action == Action::Restore => format!("Restored {count} item(s)"),
                    Ok(()) => format!("Permanently deleted {count} item(s)"),
                };
                if let Some(b) = this.bin.as_mut() {
                    b.status = status;
                    this.load_bin(cx);
                } else {
                    this.message = status;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn bin_input_focused(&self, w: &Window, cx: &App) -> bool {
        self.bin
            .as_ref()
            .is_some_and(|b| b.input.focus_handle(cx).is_focused(w))
    }

    pub(super) fn bin_command(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = self.bin.as_mut() else { return };
        self.focus.focus(w);
        match key {
            "back" | "backspace" => self.bin = None,
            "f5" => {
                b.status.clear();
                self.load_bin(cx);
            }
            "find" => b.input.update(cx, |input, cx| input.focus(w, cx)),
            "escape" if b.confirm.is_some() => b.confirm = None,
            "escape" if !b.input.read(cx).value().is_empty() => {
                b.input.update(cx, |i, cx| i.set_value("", w, cx))
            }
            "escape" => {
                b.selected.clear();
                b.anchor = None;
            }
            "all" => {
                b.confirm = None;
                b.selected.extend(&b.visible);
            }
            "up" | "down" if !b.visible.is_empty() => {
                let i = b.anchor.map_or(0, |i| {
                    if key == "up" {
                        i.saturating_sub(1)
                    } else {
                        (i + 1).min(b.visible.len() - 1)
                    }
                });
                b.select(i, false, false);
                b.scroll.scroll_to_item(i, ScrollStrategy::Center);
            }
            "restore" if b.confirm.is_none() => self.run_bin(Action::Restore, cx),
            "delete" if !b.selected.is_empty() => b.confirm = Some(Action::Delete),
            "empty-bin" if !b.rows.is_empty() => b.confirm = Some(Action::Empty),
            "confirm-bin" => {
                if let Some(action) = b.confirm.take() {
                    self.run_bin(action, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn bin_nav(&self, cx: &Context<Self>) -> Div {
        let p = self.prefs.palette();
        row()
            .px_1()
            .gap_1()
            .h(px(39.))
            .flex_shrink_0()
            .child(self.button(
                "sidebar",
                "",
                Some(if self.sidebar {
                    I::PanelLeftClose
                } else {
                    I::PanelLeftOpen
                }),
                cx,
            ))
            .child(self.button("back", "", Some(I::ArrowLeft), cx))
            .child(
                row()
                    .flex_1()
                    .px_2()
                    .gap_2()
                    .rounded_sm()
                    .h(px(32.))
                    .bg(rgb(p.panel))
                    .text_color(rgb(p.gold))
                    .child(Icon::new(I::Delete).small())
                    .child("Recycle Bin"),
            )
            .child(
                self.button("f5", "", None, cx)
                    .text_size(px(20.))
                    .child("↻"),
            )
    }

    pub(super) fn bin_disabled(&self, key: &str) -> Option<bool> {
        let b = self.bin.as_ref()?;
        Some(match key {
            "restore" | "delete" => self.bin_busy || b.selected.is_empty(),
            "empty-bin" => self.bin_busy || b.rows.is_empty(),
            "f5" | "confirm-bin" => self.bin_busy || b.loading.is_some(),
            "back" => false,
            _ => return None,
        })
    }

    pub(super) fn bin_panel(&self, b: &Bin, cx: &Context<Self>) -> Div {
        let p = self.prefs.palette();
        let button = |key, label, icon| self.button(key, label, icon, cx);
        let actions = if let Some(action) = b.confirm {
            let warning = if action == Action::Empty {
                format!(
                    "Permanently delete all {} items, including items hidden by the filter? This cannot be undone.",
                    b.rows.len()
                )
            } else if b.selected.len() == 1 {
                format!(
                    "Permanently delete “{}”? This cannot be undone.",
                    b.rows[*b.selected.first().unwrap()].name
                )
            } else {
                format!(
                    "Permanently delete {} items? This cannot be undone.",
                    b.selected.len()
                )
            };
            row()
                .gap_2()
                .px_2()
                .py_1()
                .bg(rgb(p.hover))
                .child(div().flex_1().min_w_0().child(warning))
                .child(
                    button("confirm-bin", "Delete permanently", Some(I::Delete))
                        .text_color(rgb(if p.light() { 0xab2828 } else { 0xfb8075 })),
                )
                .child(button("escape", "Cancel", None))
        } else {
            row()
                .px_2()
                .py_1()
                .gap_1()
                .flex_wrap()
                .child(button("restore", "Restore", Some(I::Undo2)))
                .child(button("delete", "Delete permanently", Some(I::Delete)))
                .child(div().flex_1())
                .child(button("empty-bin", "Empty Recycle Bin", None))
        };
        let header = row()
            .px_3()
            .gap_2()
            .h(px(30.))
            .bg(rgb(p.hover))
            .flex_shrink_0()
            .children(
                [
                    (Column::Name, "Name"),
                    (Column::Location, "Original location"),
                    (Column::Deleted, "Date deleted"),
                    (Column::Size, "Size"),
                ]
                .into_iter()
                .map(|(col, name)| {
                    row()
                        .id(name)
                        .min_w_0()
                        .gap_1()
                        .h_full()
                        .cursor_pointer()
                        .when(matches!(col, Column::Location | Column::Name), |d| {
                            d.flex_1()
                        })
                        .when(col == Column::Deleted, |d| d.w(px(175.)).flex_shrink_0())
                        .when(col == Column::Size, |d| {
                            d.w(px(96.)).flex_shrink_0().justify_end()
                        })
                        .text_color(rgb(if b.column == col { p.gold } else { p.dim }))
                        .hover(|d| d.text_color(rgb(p.text)))
                        .child(div().truncate().child(name))
                        .when(b.column == col, |d| {
                            d.child(
                                Icon::new(if b.descending {
                                    I::ArrowDown
                                } else {
                                    I::ArrowUp
                                })
                                .small(),
                            )
                        })
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.focus.focus(w);
                            if let Some(b) = this.bin.as_mut() {
                                b.descending = if col == b.column {
                                    !b.descending
                                } else {
                                    matches!(col, Column::Deleted | Column::Size)
                                };
                                b.column = col;
                                b.order();
                                cx.notify();
                            }
                        }))
                }),
            );
        let list = uniform_list(
            "bin-rows",
            b.visible.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let Some(b) = this.bin.as_ref() else {
                    return Vec::new();
                };
                range
                    .map(|i| {
                        let id = b.visible[i];
                        let r = &b.rows[id];
                        let folder = r.folder();
                        let deleted = chrono::DateTime::from_timestamp(r.deleted(), 0)
                            .map(|t| {
                                t.with_timezone(&chrono::Local)
                                    .format("%Y-%m-%d %H:%M:%S")
                                    .to_string()
                            })
                            .unwrap_or_default();
                        let tip = format!("{} · {} · Deleted {}", r.name, r.location, deleted);
                        let time = std::time::UNIX_EPOCH
                            .checked_add(std::time::Duration::from_secs(r.deleted().max(0) as u64));
                        let date = time.map(|t| this.prefs.modified(t)).unwrap_or_default();
                        row()
                            .id(("bin-row", i))
                            .w_full()
                            .h(px(32. - this.row_reduction()))
                            .px_3()
                            .gap_2()
                            .cursor_pointer()
                            .when(this.prefs.stripes && i % 2 == 1, |d| d.bg(rgb(p.panel)))
                            .when(b.selected.contains(&id), |d| d.bg(rgb(p.selected)))
                            .when(!b.selected.contains(&id), |d| {
                                d.hover(|d| d.bg(rgb(p.hover)))
                            })
                            .child(
                                row()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_2()
                                    .child(
                                        Icon::new(if folder { I::Folder } else { I::File })
                                            .small()
                                            .text_color(rgb(if folder { p.gold } else { p.dim })),
                                    )
                                    .child(div().min_w_0().truncate().child(r.name.clone())),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(rgb(p.dim))
                                    .child(r.location.clone()),
                            )
                            .child(div().w(px(175.)).flex_shrink_0().truncate().child(date))
                            .child(
                                div()
                                    .w(px(96.))
                                    .flex_shrink_0()
                                    .truncate()
                                    .text_right()
                                    .child(
                                        r.bytes()
                                            .map(|v| this.prefs.size(v))
                                            .unwrap_or_else(|| "—".into()),
                                    ),
                            )
                            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                            .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                                this.focus.focus(w);
                                if let Some(b) = this.bin.as_mut() {
                                    let m = event.modifiers();
                                    b.select(i, m.shift, m.control || m.platform);
                                    cx.notify();
                                }
                            }))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(b.scroll.clone())
        .size_full();
        let empty = if b.loading.is_some() {
            "Loading Recycle Bin…"
        } else if !b.rows.is_empty() {
            "No matching items"
        } else if b.status.starts_with("Cannot read") {
            ""
        } else {
            "Recycle Bin is empty"
        };
        let count = if b.visible.len() == b.rows.len() {
            format!("{} items", b.rows.len())
        } else {
            format!("{} of {} items", b.visible.len(), b.rows.len())
        };
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .flex_1()
            .h_full()
            .child(actions.flex_shrink_0())
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .when(b.visible.is_empty(), |d| {
                        d.child(div().p_6().text_color(rgb(p.dim)).child(empty))
                    })
                    .when(!b.visible.is_empty(), |d| {
                        d.child(list)
                            .child(gpui_component::scroll::Scrollbar::vertical(&b.scroll))
                    }),
            )
            .when(self.bin_busy || !b.status.is_empty(), |d| {
                d.child(
                    div()
                        .px_3()
                        .py_1()
                        .text_color(rgb(p.gold))
                        .child(if self.bin_busy {
                            "Working…".to_owned()
                        } else {
                            b.status.clone()
                        }),
                )
            })
            .child(
                row()
                    .h(px(35.))
                    .px_2()
                    .gap_2()
                    .flex_shrink_0()
                    .bg(rgb(p.panel))
                    .child(Icon::new(I::Search).small().text_color(rgb(p.dim)))
                    .child(
                        div()
                            .w(px(260.))
                            .min_w_0()
                            .child(Input::new(&b.input).small().cleanable(true)),
                    )
                    .child(div().flex_1())
                    .child(count)
                    .when(!b.selected.is_empty(), |d| {
                        d.child(format!("{} selected", b.selected.len()))
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Browser, Column};
    use gpui::{AppContext, Application, Timer};
    use std::{
        fs,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
    };

    #[test]
    #[ignore = "opens a GPUI window with a disposable Recycle Bin fixture"]
    fn bin_in_window() {
        let folder = std::env::temp_dir().join(format!(
            "bob-check-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&folder).unwrap();
        let name = format!(
            "{}-fixture.txt",
            folder.file_name().unwrap().to_string_lossy()
        );
        let file = folder.join(&name);
        fs::write(&file, "fixture").unwrap();
        let mut undo = bob_jobs::recycle(&file).unwrap();
        let passed = Arc::new(AtomicBool::new(false));
        let result = passed.clone();
        let path = folder.clone();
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
                    browser.update(cx, |this, cx| this.open_bin(w, cx));
                    let mut step = 0;
                    w.observe(&browser, cx, move |view, w, cx| {
                        let Some(bin) = view.read(cx).bin.as_ref() else {
                            return;
                        };
                        if bin.loading.is_some() {
                            return;
                        }
                        match step {
                            0 => {
                                step = 1;
                                let input = bin.input.clone();
                                input.update(cx, |i, cx| i.set_value(name.to_uppercase(), w, cx));
                            }
                            1 if bin.visible.len() == 1
                                && bin.rows[bin.visible[0]].name == name =>
                            {
                                step = 2;
                                view.update(cx, |this, cx| {
                                    let b = this.bin.as_mut().unwrap();
                                    b.select(0, false, false);
                                    b.column = Column::Name;
                                    b.order();
                                    let selected = b.targets(Action::Delete);
                                    let mut ok = selected.len() == 1
                                        && selected[0].name == name
                                        && selected[0].bytes() == Some(7);
                                    ok &= b.targets(Action::Empty).len() == b.rows.len();
                                    this.command("delete", w, cx);
                                    ok &=
                                        this.bin.as_ref().unwrap().confirm == Some(Action::Delete);
                                    this.command("escape", w, cx);
                                    this.command("empty-bin", w, cx);
                                    ok &= this.bin.as_ref().unwrap().confirm == Some(Action::Empty);
                                    this.command("escape", w, cx);
                                    ok &= this.bin.as_ref().unwrap().confirm.is_none()
                                        && !this.bin_busy;
                                    this.command("back", w, cx);
                                    result.store(
                                        ok && this.bin.is_none() && this.folder == path,
                                        Ordering::Relaxed,
                                    );
                                });
                                cx.quit();
                            }
                            _ => {}
                        }
                    })
                    .detach();
                    cx.spawn(async move |cx| {
                        Timer::after(std::time::Duration::from_secs(45)).await;
                        _ = cx.update(|cx| cx.quit());
                    })
                    .detach();
                    cx.new(|cx| gpui_component::Root::new(browser, w, cx))
                })
                .unwrap();
            });
        undo.undo().unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"fixture");
        fs::remove_file(file).unwrap();
        for entry in fs::read_dir(&folder).unwrap() {
            let entry = entry.unwrap();
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with(".bob-trash-")
            {
                fs::remove_file(entry.path()).unwrap();
            }
        }
        fs::remove_dir(folder).unwrap();
        assert!(passed.load(Ordering::Relaxed));
    }
}
