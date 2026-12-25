use super::*;
fn media(entry: &Entry) -> bool {
    !entry.dir
        && entry
            .path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif"
                )
            })
}
impl Browser {
    pub(super) fn row_reduction(&self) -> f32 {
        if self.prefs.compact { 4. } else { 0. }
    }
    pub(super) fn button(
        &self,
        key: &'static str,
        label: &str,
        icon: Option<I>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let palette = self.prefs.palette();
        let active = match key {
            "apply-all" => self.transfers.foreground().is_some_and(|job| job.all),
            "star" => self.prefs.stars.contains(&self.folder),
            "binary" => self.prefs.binary,
            "start-hidden" => self.prefs.start_hidden,
            "start-sidebar" => !self.prefs.hide_sidebar,
            "compact" => self.prefs.compact,
            "stripes" => self.prefs.stripes,
            "previews" => !self.prefs.no_previews,
            name if name == palette.name => true,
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
                b.cursor_pointer().hover(|b| b.bg(rgb(palette.hover)))
            })
            .when(active, |b| {
                b.bg(rgb(palette.selected)).text_color(rgb(palette.gold))
            })
            .children(icon.map(|i| Icon::new(i).small()))
            .when(matches!(key, "find" | "f5" | "settings"), |b| {
                b.tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(match key {
                        "find" => "Filter (Ctrl+F)",
                        "f5" => "Refresh (F5)",
                        _ => "Settings (Ctrl+,)",
                    })
                    .build(w, cx)
                })
            })
            .when(!label.is_empty(), |b| b.child(label.to_string()))
            .on_click(cx.listener(move |this, _, w, cx| {
                if !disabled {
                    this.command(key, w, cx)
                }
            }))
    }

    fn item(&self, i: usize, wide: bool, cx: &Context<Self>) -> Stateful<Div> {
        let palette = self.prefs.palette();
        let r = &self.rows.entry(self.visible[i]);
        let status = self.repo.changes.get(&r.name).cloned().unwrap_or_default();
        let muted = if r.hidden && !palette.light() {
            0x928c84
        } else {
            palette.dim
        };
        let color = match status.as_str() {
            "Conflict" | "Deleted" => {
                if palette.light() {
                    0xab2828
                } else {
                    0xfb4934
                }
            }
            "Modified" | "Mixed" | "Partial" => palette.gold,
            "Staged" => {
                if palette.light() {
                    0x396c0b
                } else {
                    0xb8bb26
                }
            }
            _ => palette.aqua,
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
            palette.gold
        } else {
            match kind {
                "rs" | "toml" | "json" | "yaml" | "yml" => 0xfe8019,
                "md" | "txt" | "pdf" => 0x83a598,
                "png" | "jpg" | "svg" | "webp" | "gif" => 0xd3869b,
                _ => palette.dim,
            }
        };
        let symbol = move || {
            Icon::new(if r.dir { I::Folder } else { I::File })
                .with_size(px(size))
                .text_color(rgb(tint))
        };
        let icon = if tiles && !self.prefs.no_previews && media(r) {
            #[cfg(windows)]
            let source = self.previews.get(&r.path).map(img);
            #[cfg(not(windows))]
            let source = Some(img(r.path.clone()));
            source
                .map(|image| {
                    image
                        .size(px(size))
                        .object_fit(ObjectFit::Contain)
                        .into_any_element()
                })
                .unwrap_or_else(|| symbol().into_any_element())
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
                .text_color(rgb(if r.hidden { muted } else { palette.text }))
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
                } - self.row_reduction()))
            })
            .when(
                self.prefs.stripes && !tiles && (i / self.columns) % 2 == 1,
                |b| b.bg(rgb(palette.panel)),
            )
            .when(!editing, |b| b.cursor_pointer())
            .hover(|b| b.bg(rgb(palette.hover)))
            .when(self.selected.contains(&i), |b| b.bg(rgb(palette.selected)))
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
                        div().w(px(112.)).text_color(rgb(muted)).truncate().child(
                            r.modified
                                .map(|t| self.prefs.modified(t))
                                .unwrap_or_default(),
                        ),
                    )
                })
                .child(
                    div()
                        .w(px(82.))
                        .text_right()
                        .text_color(rgb(muted))
                        .child(r.bytes.map(|n| self.prefs.size(n)).unwrap_or_default()),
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

fn divider(color: u32) -> Div {
    div().w(px(1.)).h(px(16.)).mx_1().bg(rgb(color))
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
    format_bytes(n, false)
}
impl Preferences {
    pub fn size(&self, n: u64) -> String {
        format_bytes(n, self.binary)
    }
}
fn format_bytes(n: u64, binary: bool) -> String {
    let (base, units) = if binary {
        (1024., ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"])
    } else {
        (1000., ["B", "KB", "MB", "GB", "TB", "PB", "EB"])
    };
    let mut v = n as f64;
    for unit in units {
        if v < base {
            return if unit == "B" {
                format!("{n} B")
            } else {
                format!("{v:.1} {unit}")
            };
        }
        v /= base;
    }
    unreachable!()
}

impl Render for Browser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.prefs.palette();
        let _render = bob_core::trace::span("render");
        // fixed: the inline input must be in the rendered focus tree before selection.
        if std::mem::take(&mut self.select_name)
            && matches!(self.mode, Mode::Rename | Mode::File | Mode::Folder)
        {
            window.dispatch_action(Box::new(gpui_component::input::SelectToStart), cx);
        }
        let wide = window.viewport_size().width >= px(730. + self.sidebar_width());
        let view = cx.entity().downgrade();
        let button = |key, label, icon| self.button(key, label, icon, cx);
        let mut crumbs = self
            .folder
            .ancestors()
            .take(5)
            .enumerate()
            .collect::<Vec<_>>();
        if let Some(i) = crumbs
            .iter()
            .position(|(_, path)| self.place_name(path).is_some())
        {
            crumbs.truncate(i + 1);
        }
        let path_bar = row()
            .flex_1()
            .min_w_0()
            .mx_1()
            .px_1()
            .h(px(33.))
            .bg(rgb(palette.panel))
            .rounded(px(5.))
            .when(self.mode == Mode::Go, |b| {
                b.child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(Input::new(&self.input).small()),
                )
                .child(button("escape", "", Some(I::Close)))
            })
            .when(self.mode != Mode::Go, |b| {
                b.children(crumbs.into_iter().rev().map(|(i, p)| {
                    let label = self.label(p);
                    let path = p.to_owned();
                    row()
                        .id(("crumb", i))
                        .min_w_0()
                        .gap_1()
                        .px_1()
                        .h(px(25.))
                        .rounded(px(3.))
                        .cursor_pointer()
                        .hover(|b| b.bg(rgb(palette.hover)))
                        .child(
                            div()
                                .truncate()
                                .text_color(rgb(if i == 0 { palette.gold } else { palette.text }))
                                .child(label),
                        )
                        .when(i != 0, |b| {
                            b.child(
                                Icon::new(I::ChevronRight)
                                    .small()
                                    .text_color(rgb(palette.dim)),
                            )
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
                .child(button("star", "", Some(I::Star)))
                .child(button("paths", "", Some(I::Copy)))
            });
        let nav = row()
            .px_1()
            .gap_0p5()
            .h(px(39.))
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
            .child(divider(palette.selected))
            .child(button("back", "", Some(I::ArrowLeft)))
            .child(button("forward", "", Some(I::ArrowRight)))
            .child(button("backspace", "", Some(I::ArrowUp)))
            .child(path_bar)
            .child(button("find", "", Some(I::Search)))
            .child(button("f5", "", None).text_size(px(20.)).child("↻"));
        let actions = row()
            .px_3()
            .gap_1()
            .pb_1()
            .flex_wrap()
            .child(button("folder", "Folder", Some(I::Plus)))
            .child(button("file", "File", Some(I::Plus)))
            .child(divider(palette.selected))
            .child(button("copy", "Copy", None))
            .child(button("cut", "Cut", None))
            .child(button("paste", "Paste", None))
            .child(button("f2", "Rename", None))
            .child(button("delete", "Trash", None))
            .child(div().flex_1())
            .child(divider(palette.selected))
            .child(button("hidden", "Hidden", Some(I::Eye)))
            .when(self.repo.root.is_some(), |b| {
                b.child(button("root", "Repo root", None))
                    .child(button("git", "Changes", None))
            });
        let prompt = row()
            .px_4()
            .gap_2()
            .py_2()
            .bg(rgb(palette.hover))
            .child(div().truncate().child(if self.selected.len() > 1 {
                format!("Move {} items to Trash?", self.selected.len())
            } else if self.mode == Mode::Trash {
                format!(
                    "Move “{}” to Trash?",
                    self.current().map(|r| r.name).unwrap_or_default()
                )
            } else {
                String::new()
            }))
            .child(button("escape", "Cancel", None))
            .child(button("enter", "Move to Trash", None));
        let headings = row()
            .bg(rgb(palette.hover))
            .h(px(30.))
            .px_4()
            .gap_2()
            .text_color(rgb(palette.dim))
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
                            .hover(|b| b.text_color(rgb(palette.gold)))
                            .child(title)
                            .when(self.sort == col, |b| {
                                b.text_color(rgb(palette.text)).child(
                                    Icon::new(if self.descending {
                                        I::ChevronDown
                                    } else {
                                        I::ChevronUp
                                    })
                                    .small()
                                    .text_color(rgb(palette.gold)),
                                )
                            })
                            .on_click(cx.listener(move |this, _, w, cx| this.command(key, w, cx)))
                    }),
            );
        let columns = self
            .layout
            .columns(f32::from(window.viewport_size().width) - self.sidebar_width());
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
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                #[cfg(windows)]
                if this.layout.icon_size() > 16. && !this.prefs.no_previews {
                    let paths = (range.start * columns
                        ..(range.end * columns).min(this.visible.len()))
                        .map(|i| this.rows.entry(this.visible[i]))
                        .filter(media)
                        .map(|r| r.path)
                        .collect();
                    this.previews.request(this.generation, paths, _window);
                }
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
            .px_2()
            .gap_2()
            .bg(rgb(palette.panel))
            .child(
                row()
                    .w(px(208.))
                    .min_w_0()
                    .gap_1()
                    .text_color(rgb(palette.dim))
                    .child(Icon::new(I::Search).small())
                    .when(self.mode == Mode::Find, |b| {
                        b.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&self.input).small().cleanable(true)),
                        )
                    })
                    .when(self.mode != Mode::Find, |b| {
                        b.child(
                            div()
                                .id("filter-footer")
                                .flex_1()
                                .truncate()
                                .cursor_text()
                                .child(if self.query.is_empty() {
                                    format!("Filter {} items…", self.visible.len())
                                } else {
                                    self.query.clone()
                                })
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.command("find", w, cx)),
                                ),
                        )
                    }),
            )
            .text_sm()
            .child(format!("{} items", self.visible.len()))
            .when(!self.selected.is_empty(), |b| {
                b.child(format!("{} selected", self.selected.len()))
            })
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_color(rgb(palette.gold))
                    .child(info),
            )
            .child(
                row()
                    .id("branches-toggle")
                    .max_w(px(390.))
                    .min_w_0()
                    .text_color(rgb(palette.aqua))
                    .child(div().truncate().child(branch))
                    .when(self.repo.root.is_some(), |b| {
                        b.cursor_pointer()
                            .gap_1()
                            .px_1()
                            .rounded_sm()
                            .hover(|b| b.bg(rgb(palette.hover)))
                            .child(Icon::new(I::ChevronUp).small())
                            .on_click(cx.listener(|this, _, w, cx| this.command("branches", w, cx)))
                    }),
            )
            .child(self.view_button(cx));
        div()
            .relative()
            .child(self.wheel_listener(cx))
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::address_key))
            .on_key_down(cx.listener(Self::key))
            .flex()
            .size_full()
            .bg(rgb(palette.bg))
            .text_color(rgb(palette.text))
            .text_size(px(14. + self.prefs.font as f32))
            .flex_col()
            .child(self.tab_bar(f32::from(window.viewport_size().width), cx))
            .child(nav)
            .when(self.transfers.active(), |b| {
                b.child(
                    row()
                        .px_3()
                        .gap_1()
                        .bg(rgb(palette.hover))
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
                    .when(self.sidebar, |b| b.child(self.sidebar_view(cx)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .h_full()
                            .pt_0p5()
                            .when(self.mode != Mode::Trash, |b| b.child(actions))
                            .when(self.mode == Mode::Trash, |b| b.child(prompt))
                            .when(self.layout == Layout::Details, |b| b.child(headings))
                            .when(matches!(self.mode, Mode::Folder | Mode::File), |b| {
                                b.child(
                                    row()
                                        .flex_shrink_0()
                                        .px_4()
                                        .gap_2()
                                        .h(px(35.))
                                        .bg(rgb(palette.selected))
                                        .child(
                                            Icon::new(if self.mode == Mode::Folder {
                                                I::Folder
                                            } else {
                                                I::File
                                            })
                                            .small()
                                            .text_color(rgb(palette.gold)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .max_w(px(380.))
                                                .child(Input::new(&self.input).small()),
                                        ),
                                )
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .when(
                                        self.visible.is_empty()
                                            && !matches!(self.mode, Mode::Folder | Mode::File),
                                        |b| {
                                            b.child(
                                                div()
                                                    .p_6()
                                                    .text_color(rgb(palette.dim))
                                                    .child(empty.to_owned()),
                                            )
                                        },
                                    )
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
            .when(self.mode == Mode::Go, |b| {
                b.child(
                    div()
                        .absolute()
                        .top(px(73.))
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, w, cx| this.command("escape", w, cx)),
                        ),
                )
                .child(self.suggestions(window, cx))
            })
            .when(self.picker, |b| b.child(self.view_picker(cx)))
            .when(self.settings, |b| {
                b.child(self.settings_panel(f32::from(window.viewport_size().height), cx))
            })
            .when_some(self.branches.as_ref(), |b, panel| {
                b.child(self.branch_panel(panel, cx))
            })
    }
}
