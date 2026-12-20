use super::*;
impl Browser {
    fn button(
        &self,
        key: &'static str,
        label: &str,
        icon: Option<I>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let active = match key {
            "apply-all" => self.transfers.foreground().is_some_and(|job| job.all),
            "hidden" => self.hidden,
            "git" => self.changed,
            "find" => !self.query.is_empty(),
            "enter" => true,
            _ => false,
        };
        let disabled = match key {
            "back" => self.back.is_empty(),
            "forward" => self.forward.is_empty(),
            "backspace" => self.folder.parent().is_none(),
            "copy" | "cut" | "delete" => self.selected.is_empty(),
            "f2" => self.selected.len() != 1,
            "paste" => !self.can_paste(),
            _ => false,
        };
        row()
            .id(key)
            .h(px(29.))
            .gap_1()
            .px_2()
            .rounded(px(4.))
            .when(disabled, |b| b.text_color(rgb(0x928374)))
            .when(!disabled, |b| {
                b.cursor_pointer().hover(|b| b.bg(rgb(HOVER)))
            })
            .when(active, |b| b.bg(rgb(SELECTED)).text_color(rgb(GOLD)))
            .children(icon.map(|i| Icon::new(i).small()))
            .when(!label.is_empty(), |b| b.child(label.to_string()))
            .on_click(cx.listener(move |this, _, w, cx| {
                if !disabled {
                    this.command(key, w, cx)
                }
            }))
    }

    fn item(&self, i: usize, wide: bool, cx: &Context<Self>) -> Stateful<Div> {
        let r = &self.rows.entry(self.visible[i]);
        let status = self.repo.changes.get(&r.name).cloned().unwrap_or_default();
        let muted = if r.hidden { 0x928c84 } else { DIM };
        let color = match status.as_str() {
            "Conflict" | "Deleted" => 0xfb4934,
            "Modified" | "Mixed" | "Partial" => GOLD,
            "Staged" => 0xb8bb26,
            _ => AQUA,
        };
        let kind = if r.dir {
            "Folder"
        } else {
            r.path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("File")
        };
        let size = self.layout.icon_size();
        let tiles = size > 16.;
        let editing = self.mode == Mode::Rename && self.selected.contains(&i);
        let tint = if r.hidden {
            muted
        } else if r.dir {
            GOLD
        } else {
            match kind {
                "rs" | "toml" | "json" | "yaml" | "yml" => 0xfe8019,
                "md" | "txt" | "pdf" => 0x83a598,
                "png" | "jpg" | "svg" | "webp" | "gif" => 0xd3869b,
                _ => DIM,
            }
        };
        let symbol = move || {
            Icon::new(if r.dir { I::Folder } else { I::File })
                .with_size(px(size))
                .text_color(rgb(tint))
        };
        let icon = if tiles
            && !r.dir
            && matches!(
                kind.to_ascii_lowercase().as_str(),
                "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif"
            ) {
            img(r.path.clone())
                .size(px(size))
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        } else {
            symbol().into_any_element()
        };
        let filename = if editing {
            div()
                .min_w_0()
                .when(tiles, |b| b.w(px(size + 48.)))
                .when(!tiles, |b| b.flex_1())
                .child(Input::new(&self.input).small())
        } else {
            div()
                .min_w_0()
                .truncate()
                // fixed: a percentage width can collapse while measuring a virtual row.
                .when(tiles, |b| b.w(px(size + 48.)).text_center())
                .when(!tiles, |b| b.flex_1())
                .text_color(rgb(if r.hidden { muted } else { TEXT }))
                .child(r.name.clone())
        };
        row()
            .id(("entry", i))
            .flex_1()
            .min_w_0()
            .gap_2()
            .when(tiles, |b| {
                b.flex_col().justify_center().px_2().h(px(size + 54.))
            })
            .when(!tiles, |b| {
                b.px_4().h(px(if self.layout == Layout::List {
                    28.
                } else {
                    32.
                }))
            })
            .when(!editing, |b| b.cursor_pointer())
            .hover(|b| b.bg(rgb(HOVER)))
            .when(self.selected.contains(&i), |b| b.bg(rgb(SELECTED)))
            .child(icon)
            .child(filename)
            .when(self.layout == Layout::Details, |b| {
                b.child(
                    div()
                        .w(px(100.))
                        .text_sm()
                        .text_color(rgb(if r.hidden { muted } else { color }))
                        .child(status),
                )
                .child(
                    div()
                        .w(px(86.))
                        .truncate()
                        .text_color(rgb(muted))
                        .child(kind.to_owned()),
                )
                .when(wide, |b| {
                    b.child(
                        div()
                            .w(px(112.))
                            .text_color(rgb(muted))
                            .child(r.modified.map(age).unwrap_or_default()),
                    )
                })
                .child(
                    div()
                        .w(px(82.))
                        .text_right()
                        .text_color(rgb(muted))
                        .child(r.bytes.map(size_label).unwrap_or_default()),
                )
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, w, cx| {
                    if this.mode != Mode::Browse || i >= this.visible.len() {
                        return;
                    }
                    cx.stop_propagation();
                    this.focus.focus(w);
                    if !this.selected.contains(&i) {
                        this.select(i, false, false);
                    }
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                if !matches!(this.mode, Mode::Browse | Mode::Find) || i >= this.visible.len() {
                    return;
                }
                this.mode = Mode::Browse;
                this.focus.focus(w);
                let m = e.modifiers();
                this.select(i, m.shift, m.control || m.platform);
                if e.click_count() == 2 {
                    this.open(cx)
                }
                cx.notify()
            }))
    }
}

pub(super) const BG: u32 = 0x282828;
pub(super) const PANEL: u32 = 0x1d2021;
pub(super) const HOVER: u32 = 0x3c3836;
pub(super) const SELECTED: u32 = 0x504945;
pub(super) const TEXT: u32 = 0xebdbb2;
pub(super) const DIM: u32 = 0xbdae93;
pub(super) const AQUA: u32 = 0x8ec07c;
pub(super) const GOLD: u32 = 0xfabd2f;

fn divider() -> Div {
    div().w(px(1.)).h(px(16.)).mx_1().bg(rgb(SELECTED))
}
pub(super) fn row() -> Div {
    div().flex().items_center()
}
pub(super) fn age(time: std::time::SystemTime) -> String {
    let Ok(d) = time.elapsed() else {
        return "In the future".into();
    };
    let s = d.as_secs();
    match s {
        0..60 => "Just now".into(),
        60..3600 => format!("{} min ago", s / 60),
        3600..86400 => format!("{} h ago", s / 3600),
        _ => format!("{} d ago", s / 86400),
    }
}
pub(super) fn size_label(n: u64) -> String {
    let mut v = n as f64;
    for unit in ["B", "KB", "MB", "GB", "TB", "PB", "EB"] {
        if v < 1000. {
            return if unit == "B" {
                format!("{n} B")
            } else {
                format!("{v:.1} {unit}")
            };
        }
        v /= 1000.;
    }
    unreachable!()
}

impl Render for Browser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _render = bob_core::trace::span("render");
        // fixed: the inline input must be in the rendered focus tree before selection.
        if std::mem::take(&mut self.select_stem) && self.mode == Mode::Rename {
            window.dispatch_action(Box::new(gpui_component::input::SelectToStart), cx);
        }
        let wide = window.viewport_size().width >= px(if self.sidebar { 910. } else { 730. });
        let view = cx.entity().downgrade();
        let button = |key, label, icon| self.button(key, label, icon, cx);
        let sidebar = div()
            .id("places")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(172.))
            .h_full()
            .overflow_y_scroll()
            .bg(rgb(PANEL))
            .px_2()
            .py_3()
            .gap_1();
        let mut sidebar = sidebar;
        for (heading, drives) in [("Places", false), ("Drives", true)] {
            sidebar = sidebar.child(
                div()
                    .px_2()
                    .py_1()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(DIM))
                    .when(drives, |b| {
                        b.mt_4().pt_3().border_t_1().border_color(rgb(HOVER))
                    })
                    .child(heading),
            );
            for (i, (name, path)) in self.places.iter().enumerate() {
                if (path.parent().is_none() && i >= 2) != drives {
                    continue;
                }
                let path = path.clone();
                let icon = match name.as_str() {
                    "Home" => I::User,
                    "Start folder" => I::Star,
                    "Desktop" => I::LayoutDashboard,
                    "Downloads" => I::ArrowDown,
                    "Documents" => I::File,
                    "Pictures" => I::Frame,
                    _ => I::Inbox,
                };
                sidebar = sidebar.child(
                    row()
                        .id(("place", i))
                        .px_2()
                        .gap_2()
                        .h(px(32.))
                        .flex_shrink_0()
                        .rounded(px(4.))
                        .cursor_pointer()
                        .when(path == self.folder, |b| {
                            b.bg(rgb(HOVER)).text_color(rgb(GOLD))
                        })
                        .hover(|b| b.bg(rgb(HOVER)))
                        .child(
                            Icon::new(icon)
                                .small()
                                .text_color(rgb(if path == self.folder { GOLD } else { DIM })),
                        )
                        .child(name.clone())
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if this.mode == Mode::Browse {
                                this.focus.focus(w);
                                this.navigate(path.clone(), cx)
                            }
                        })),
                );
            }
        }
        let crumbs = self
            .folder
            .ancestors()
            .take(5)
            .enumerate()
            .collect::<Vec<_>>();
        let path_bar = row()
            .flex_1()
            .min_w_0()
            .mx_1()
            .px_1()
            .h(px(33.))
            .bg(rgb(PANEL))
            .rounded(px(5.))
            .children(crumbs.into_iter().rev().map(|(i, p)| {
                let label = p
                    .file_name()
                    .unwrap_or(p.as_os_str())
                    .to_string_lossy()
                    .into_owned();
                let path = p.to_owned();
                row()
                    .id(("crumb", i))
                    .min_w_0()
                    .gap_1()
                    .px_1()
                    .h(px(25.))
                    .rounded(px(3.))
                    .cursor_pointer()
                    .hover(|b| b.bg(rgb(HOVER)))
                    .child(
                        div()
                            .truncate()
                            .text_color(rgb(if i == 0 { GOLD } else { TEXT }))
                            .child(label),
                    )
                    .when(i != 0, |b| {
                        b.child(Icon::new(I::ChevronRight).small().text_color(rgb(DIM)))
                    })
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if this.mode != Mode::Browse {
                            return;
                        }
                        if i == 0 {
                            this.command("go", w, cx)
                        } else {
                            this.focus.focus(w);
                            this.navigate(path.clone(), cx)
                        }
                    }))
            }))
            .child(
                div()
                    .id("go")
                    .flex_1()
                    .h_full()
                    .cursor_text()
                    .on_click(cx.listener(|this, _, w, cx| this.command("go", w, cx))),
            )
            .child(button("paths", "", Some(I::Copy)));
        let nav = row()
            .px_3()
            .gap_1()
            .h(px(54.))
            .flex_shrink_0()
            .child(button(
                "sidebar",
                "",
                Some(if self.sidebar {
                    I::PanelLeftClose
                } else {
                    I::PanelLeftOpen
                }),
            ))
            .child(divider())
            .child(button("back", "", Some(I::ArrowLeft)))
            .child(button("forward", "", Some(I::ArrowRight)))
            .child(button("backspace", "", Some(I::ArrowUp)))
            .child(path_bar)
            .child(button("find", "Filter", Some(I::Search)))
            .child(button("f5", "Refresh", None));
        let actions = row()
            .px_3()
            .gap_1()
            .pb_2()
            .flex_wrap()
            .child(button("folder", "Folder", Some(I::Plus)))
            .child(button("file", "File", Some(I::Plus)))
            .child(divider())
            .child(button("copy", "Copy", None))
            .child(button("cut", "Cut", None))
            .child(button("paste", "Paste", None))
            .child(button("f2", "Rename", None))
            .child(button("delete", "Trash", None))
            .child(div().flex_1())
            .child(divider())
            .child(button("hidden", "Hidden", Some(I::Eye)))
            .when(self.repo.root.is_some(), |b| {
                b.child(button("root", "Repo root", None))
                    .child(button("git", "Changes", None))
            });
        let prompt = row()
            .px_4()
            .gap_2()
            .py_2()
            .bg(rgb(HOVER))
            .child(div().truncate().child(match self.mode {
                Mode::Trash if self.selected.len() > 1 => {
                    format!("Move {} items to Trash?", self.selected.len())
                }
                Mode::Trash => format!(
                    "Move “{}” to Trash?",
                    self.current().map(|r| r.name).unwrap_or_default()
                ),
                Mode::File => "New file".into(),
                Mode::Folder => "New folder".into(),
                Mode::Rename => "Rename".into(),
                Mode::Go => "Go to".into(),
                _ => "Filter names".into(),
            }))
            .when(self.mode != Mode::Trash, |b| {
                b.child(div().flex_1().child(Input::new(&self.input).small()))
            })
            .child(button("escape", "Cancel", None))
            .child(button(
                "enter",
                if self.mode == Mode::Trash {
                    "Move to Trash"
                } else {
                    "Apply"
                },
                None,
            ));
        let headings = row()
            .bg(rgb(HOVER))
            .h(px(30.))
            .px_4()
            .gap_2()
            .text_color(rgb(DIM))
            .flex_shrink_0()
            .children(
                Sort::COLUMNS
                    .into_iter()
                    .filter(|(col, _)| wide || *col != Sort::Modified)
                    .map(|(col, title)| {
                        let key = match col {
                            Sort::Name => "sort-name",
                            Sort::Kind => "sort-type",
                            Sort::Size => "sort-size",
                            Sort::Modified => "sort-modified",
                            Sort::Git => "sort-git",
                        };
                        let heading = match col {
                            Sort::Name => row().flex_1(),
                            Sort::Kind => row().w(px(86.)),
                            Sort::Size => row().w(px(82.)).justify_end(),
                            Sort::Git => row().w(px(100.)),
                            Sort::Modified => row().w(px(112.)),
                        };
                        heading
                            .id(key)
                            .gap_1()
                            .h_full()
                            .cursor_pointer()
                            .hover(|b| b.text_color(rgb(GOLD)))
                            .child(title)
                            .when(self.sort == col, |b| {
                                b.text_color(rgb(TEXT)).child(
                                    Icon::new(if self.descending {
                                        I::ChevronDown
                                    } else {
                                        I::ChevronUp
                                    })
                                    .small()
                                    .text_color(rgb(GOLD)),
                                )
                            })
                            .on_click(cx.listener(move |this, _, w, cx| this.command(key, w, cx)))
                    }),
            );
        let columns = self.layout.columns(
            f32::from(window.viewport_size().width) - if self.sidebar { 172. } else { 0. },
        );
        if self.columns != columns {
            let first = self
                .selected
                .first()
                .copied()
                .unwrap_or_else(|| self.first_visible());
            self.columns = columns;
            self.scroll
                .scroll_to_item(first / columns, ScrollStrategy::Top);
        }
        let list = uniform_list(
            "files",
            self.visible.len().div_ceil(columns),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|line| {
                        let start = line * columns;
                        let end = (start + columns).min(this.visible.len());
                        row()
                            .w_full()
                            .children((start..end).map(|i| this.item(i, wide, cx)))
                            .children((end..start + columns).map(|_| div().flex_1()))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(self.scroll.clone())
        .size_full();
        let empty = if self.loading {
            "Reading folder…"
        } else if !self.message.is_empty() && self.rows.is_empty() {
            &self.message
        } else if self.rows.is_empty() {
            "Empty folder"
        } else {
            "No matching items"
        };
        let info = if self.transfers.active() {
            self.transfers.status()
        } else if self.busy {
            "Working…".into()
        } else if !self.message.is_empty() {
            self.message.clone()
        } else if !self.query.is_empty() {
            format!("Filter “{}” · Esc to clear", self.query)
        } else if let Some((paths, cut)) = &self.clipboard {
            format!(
                "{} {}",
                if *cut { "Cut" } else { "Copied" },
                if paths.len() == 1 {
                    paths[0].file_name().unwrap().to_string_lossy().into_owned()
                } else {
                    format!("{} items", paths.len())
                }
            )
        } else {
            String::new()
        };
        let mut branch = self.repo.branch.clone();
        if self.repo.deleted > 0 {
            branch.push_str(&format!(" · {} deleted", self.repo.deleted))
        }
        let button = |key, label, icon| self.button(key, label, icon, cx);
        let footer = row()
            .h(px(33.))
            .flex_shrink_0()
            .px_4()
            .gap_4()
            .bg(rgb(PANEL))
            .text_sm()
            .child(format!("{} items", self.visible.len()))
            .when(!self.selected.is_empty(), |b| {
                b.child(format!("{} selected", self.selected.len()))
            })
            .child(div().flex_1().truncate().text_color(rgb(GOLD)).child(info))
            .child(
                div()
                    .max_w(px(390.))
                    .truncate()
                    .text_color(rgb(AQUA))
                    .child(branch),
            )
            .child(self.view_button(cx));
        div()
            .relative()
            .child(self.wheel_listener(cx))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .flex()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .text_size(px(14.))
            .flex_col()
            .child(nav)
            .when(self.transfers.active(), |b| {
                b.child(
                    row()
                        .px_3()
                        .gap_1()
                        .bg(rgb(HOVER))
                        .when(
                            self.transfers.foreground().is_some_and(|job| job.conflict),
                            |b| {
                                if self.transfers.foreground().is_some_and(|job| job.locked) {
                                    return b
                                        .child(button("retry", "Retry", None))
                                        .child(button("skip", "Skip", None));
                                }
                                b.child(button("skip", "Skip", None))
                                    .child(button("both", "Keep both", None))
                                    .child(button("replace", "Replace", None))
                                    .child(button("apply-all", "Apply to all", None))
                            },
                        )
                        .when(
                            !self.transfers.foreground().is_some_and(|job| job.conflict),
                            |b| {
                                b.child(button(
                                    "pause-job",
                                    if self.transfers.foreground().is_some_and(|job| job.paused) {
                                        "Resume"
                                    } else {
                                        "Pause"
                                    },
                                    None,
                                ))
                            },
                        )
                        .child(button("cancel-job", "Cancel", None)),
                )
            })
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .when(self.sidebar, |b| b.child(sidebar))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .h_full()
                            .pt_2()
                            .when(matches!(self.mode, Mode::Browse | Mode::Rename), |b| {
                                b.child(actions)
                            })
                            .when(!matches!(self.mode, Mode::Browse | Mode::Rename), |b| {
                                b.child(prompt)
                            })
                            .when(self.layout == Layout::Details, |b| b.child(headings))
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .when(self.visible.is_empty(), |b| {
                                        b.child(
                                            div()
                                                .p_6()
                                                .text_color(rgb(DIM))
                                                .child(empty.to_owned()),
                                        )
                                    })
                                    .when(!self.visible.is_empty(), |b| {
                                        b.relative().child(list).child(
                                            gpui_component::scroll::Scrollbar::vertical(
                                                &self.scroll,
                                            ),
                                        )
                                    })
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(|this, _, w, cx| {
                                            if this.mode == Mode::Browse {
                                                this.selected.clear();
                                                this.anchor = None;
                                                this.focus.focus(w);
                                                cx.notify();
                                            }
                                        }),
                                    )
                                    .context_menu(move |menu, w, cx| {
                                        Browser::context(menu, w, cx, view.clone())
                                    }),
                            )
                            .child(footer),
                    ),
            )
            .when(self.picker, |b| b.child(self.view_picker(cx)))
    }
}
