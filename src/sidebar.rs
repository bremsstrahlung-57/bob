use super::*;
#[cfg(windows)]
use gpui_component::tooltip::Tooltip;

#[derive(Clone, Copy, PartialEq)]
enum Section {
    Starred,
    Storage,
    Places,
}

impl Browser {
    pub(super) fn sidebar_width(&self) -> f32 {
        if self.sidebar {
            190. + 8. * f32::from(self.prefs.font.max(0))
        } else {
            0.
        }
    }

    #[cfg(windows)]
    pub(super) fn refresh_drives(&mut self, cx: &mut Context<Self>) {
        if cfg!(test)
            || !self.sidebar
            || self.prefs.collapsed[Section::Storage as usize]
            || self.drive_task.is_some()
        {
            return;
        }
        self.drive_task = Some(cx.spawn(async move |view, cx| {
            let drives = cx
                .background_executor()
                .spawn(async { bob_fs_backend::drives() })
                .await;
            _ = view.update(cx, |this, cx| {
                this.drives = drives;
                this.drive_task = None;
                cx.notify();
            });
        }));
    }

    fn section(&self, section: Section, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.prefs.palette();
        let (title, icon) = match section {
            Section::Starred => ("Starred", I::Star),
            Section::Storage => ("Storage", I::Inbox),
            Section::Places => ("Places", I::Folder),
        };
        let index = section as usize;
        let collapsed = self.prefs.collapsed[index];
        row()
            .id(title)
            .h(px(30.))
            .px_2()
            .gap_2()
            .rounded_sm()
            .flex_shrink_0()
            .cursor_pointer()
            .text_color(rgb(p.dim))
            .hover(|b| b.bg(rgb(p.hover)).text_color(rgb(p.text)))
            .child(Icon::new(icon).small())
            .child(div().flex_1().child(title))
            .child(
                Icon::new(if collapsed {
                    I::ChevronRight
                } else {
                    I::ChevronDown
                })
                .small(),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.prefs.collapsed[index] = !this.prefs.collapsed[index];
                #[cfg(windows)]
                if section == Section::Storage {
                    this.refresh_drives(cx);
                }
                this.save_preferences(cx);
                cx.notify();
            }))
    }

    fn destination(
        &self,
        id: (&'static str, usize),
        path: PathBuf,
        icon: I,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = self.prefs.palette();
        row()
            .id(id)
            .min_w_0()
            .pl_4()
            .pr_2()
            .gap_2()
            .h(px(30.))
            .flex_shrink_0()
            .rounded_sm()
            .cursor_pointer()
            .hover(|b| b.bg(rgb(p.hover)))
            .when(path == self.folder, |b| {
                b.bg(rgb(p.hover)).text_color(rgb(p.gold))
            })
            .child(
                Icon::new(icon)
                    .small()
                    .text_color(rgb(if path == self.folder { p.gold } else { p.dim })),
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                if this.mode == Mode::Browse {
                    this.focus.focus(w);
                    this.navigate(path.clone(), cx)
                }
            }))
    }

    pub(super) fn sidebar_view(&self, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.prefs.palette();
        let [stars_closed, storage_closed, places_closed] = self.prefs.collapsed;
        let mut sidebar = div()
            .id("places")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(self.sidebar_width()))
            .h_full()
            .overflow_y_scroll()
            .bg(rgb(p.panel))
            .px_1()
            .py_2()
            .gap_0p5();
        if !self.prefs.stars.is_empty() {
            sidebar = sidebar.child(self.section(Section::Starred, cx));
            if !stars_closed {
                for (i, path) in self.prefs.stars.iter().enumerate() {
                    let remove = path.clone();
                    sidebar = sidebar.child(
                        row()
                            .flex_shrink_0()
                            .child(
                                self.destination(("starred", i), path.clone(), I::Folder, cx)
                                    .flex_1()
                                    .child(div().truncate().child(self.label(path))),
                            )
                            .child(
                                row()
                                    .id(("unstar", i))
                                    .p_1()
                                    .cursor_pointer()
                                    .text_color(rgb(p.dim))
                                    .hover(|b| b.text_color(rgb(p.gold)))
                                    .child(Icon::new(I::StarOff).small())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_star(remove.clone(), cx)
                                    })),
                            ),
                    );
                }
            }
        }
        sidebar = sidebar.child(self.section(Section::Storage, cx));
        if !storage_closed {
            #[cfg(windows)]
            for (i, drive) in self.drives.iter().enumerate() {
                let mut label = div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(drive.name.clone()));
                let mut button = self
                    .destination(("drive", i), drive.root.clone(), I::Inbox, cx)
                    .h(px(36.));
                if let Some((free, total)) = drive.space {
                    let used = 1. - free as f64 / total as f64;
                    let color = if used >= 0.9 { 0xf05c60 } else { p.aqua };
                    let tip = format!(
                        "{} · {} free of {}",
                        drive.name,
                        self.prefs.size(free),
                        self.prefs.size(total)
                    );
                    button = button.tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx));
                    label = label.child(
                        div()
                            .mt_0p5()
                            .h(px(4.))
                            .w_full()
                            .bg(rgb(p.selected))
                            .child(div().h_full().w(relative(used as f32)).bg(rgb(color))),
                    );
                }
                sidebar = sidebar.child(button.child(label));
            }
            #[cfg(not(windows))]
            {
                sidebar = sidebar.child(
                    self.destination(("drive", 0), "/".into(), I::Inbox, cx)
                        .child("Filesystem"),
                );
            }
        }
        sidebar = sidebar.child(self.section(Section::Places, cx));
        if !places_closed {
            for (i, (name, path)) in self.places.iter().enumerate() {
                let icon = match name.as_str() {
                    "Home" => I::User,
                    "Start folder" => I::FolderOpen,
                    "Desktop" => I::LayoutDashboard,
                    "Downloads" => I::ArrowDown,
                    "Documents" => I::File,
                    "Pictures" | "Videos" => I::Frame,
                    _ => I::Inbox,
                };
                sidebar = sidebar.child(
                    self.destination(("place", i), path.clone(), icon, cx)
                        .child(div().truncate().child(name.clone())),
                );
            }
        }
        sidebar
    }
}
