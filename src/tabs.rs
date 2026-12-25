use super::*;
use std::path::Path;

pub(super) struct Tab {
    #[cfg(windows)]
    bin: Option<bin_view::Bin>,
    folder: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    query: String,
    changed: bool,
    layout: Layout,
    sort: Sort,
    descending: bool,
}

impl Browser {
    pub(super) fn place_name(&self, path: &Path) -> Option<&str> {
        self.places
            .iter()
            .skip(2)
            .find(|(_, p)| p == path && p.parent().is_some())
            .map(|(name, _)| name.as_str())
    }
    pub(super) fn label(&self, path: &Path) -> String {
        self.place_name(path).map(str::to_owned).unwrap_or_else(|| {
            path.file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned()
        })
    }
    fn take_tab(&mut self) -> Tab {
        Tab {
            #[cfg(windows)]
            bin: self.bin.take(),
            folder: std::mem::take(&mut self.folder),
            back: std::mem::take(&mut self.back),
            forward: std::mem::take(&mut self.forward),
            query: std::mem::take(&mut self.query),
            changed: std::mem::take(&mut self.changed),
            layout: self.layout,
            sort: self.sort,
            descending: self.descending,
        }
    }
    fn activate(&mut self, index: usize, cx: &mut Context<Self>) {
        let tab = self.tabs.remove(index);
        #[cfg(windows)]
        {
            self.bin = tab.bin;
            self.load_bin(cx);
        }
        self.folder = tab.folder;
        self.back = tab.back;
        self.forward = tab.forward;
        self.layout = tab.layout;
        self.query = tab.query;
        self.changed = tab.changed;
        self.sort = tab.sort;
        self.descending = tab.descending;
        self.active = index;
        self.picker = false;
        self.message.clear();
        self.scan_folder(true, cx);
    }
    pub(super) fn switch_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.active == index || index > self.tabs.len() || self.mode != Mode::Browse {
            return;
        }
        let old = self.take_tab();
        self.tabs.insert(self.active, old);
        self.activate(index, cx);
    }
    pub(super) fn new_tab(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let old = self.take_tab();
        self.tabs.insert(self.active, old);
        self.active += 1;
        self.visit(path, cx);
    }
    pub(super) fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.tabs.is_empty() || index > self.tabs.len() || self.mode != Mode::Browse {
            return;
        }
        if self.active == index {
            self.activate(index.min(self.tabs.len() - 1), cx);
        } else {
            self.tabs.remove(if index < self.active {
                self.active -= 1;
                index
            } else {
                index - 1
            });
            cx.notify();
        }
    }
    pub(super) fn tab_bar(&self, width: f32, cx: &Context<Self>) -> Div {
        let p = self.prefs.palette();
        let count = self.tabs.len() + 1;
        let capacity = (((width - 200.) / 128.) as usize).max(1);
        let first = (self.active + 1).saturating_sub(capacity);
        let overflow = count > capacity;
        row()
            .bg(rgb(p.panel))
            .px_2()
            .gap_1()
            .h(px(34.))
            .flex_shrink_0()
            .when(overflow, |b| {
                b.child(self.button("prev-tab", "", Some(I::ArrowLeft), cx))
            })
            .children((first..count).take(capacity).map(|i| {
                let active = i == self.active;
                #[cfg(windows)]
                let recycle = if active {
                    self.bin.is_some()
                } else {
                    self.tabs[if i < self.active { i } else { i - 1 }]
                        .bin
                        .is_some()
                };
                #[cfg(not(windows))]
                let recycle = false;
                let folder = if active {
                    &self.folder
                } else {
                    &self.tabs[if i < self.active { i } else { i - 1 }].folder
                };
                row()
                    .h(px(29.))
                    .min_w_0()
                    .w(px(174.))
                    .px_1()
                    .rounded_sm()
                    .when(active, |b| b.bg(rgb(p.selected)).text_color(rgb(p.gold)))
                    .child(
                        row()
                            .id(("tab", i))
                            .h_full()
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .px_1()
                            .cursor_pointer()
                            .hover(|b| b.text_color(rgb(p.gold)))
                            .child(
                                Icon::new(if recycle {
                                    I::Delete
                                } else if active {
                                    I::FolderOpen
                                } else {
                                    I::Folder
                                })
                                .small(),
                            )
                            .child(div().truncate().child(if recycle {
                                "Recycle Bin".to_owned()
                            } else {
                                self.label(folder)
                            }))
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if this.mode == Mode::Browse {
                                    this.focus.focus(w);
                                    this.switch_tab(i, cx)
                                }
                            })),
                    )
                    .when(count > 1, |b| {
                        b.child(
                            row()
                                .id(("close-tab", i))
                                .p_1()
                                .rounded_sm()
                                .cursor_pointer()
                                .hover(|b| b.bg(rgb(p.hover)))
                                .child(Icon::new(I::Close).small())
                                .on_click(cx.listener(move |this, _, _, cx| this.close_tab(i, cx))),
                        )
                    })
            }))
            .when(overflow, |b| {
                b.child(self.button("next-tab", "", Some(I::ArrowRight), cx))
            })
            .child(self.button("new-tab", "", Some(I::Plus), cx))
            .child(div().flex_1())
            .child(self.button("settings", "", Some(I::Settings), cx))
    }
}
