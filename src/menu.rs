use super::*;
use gpui_component::menu::{PopupMenu, PopupMenuItem};

impl Browser {
    pub(super) fn context(
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
        view: WeakEntity<Self>,
    ) -> PopupMenu {
        let Some(entity) = view.upgrade() else {
            return menu;
        };
        let browser = entity.read(cx);
        if browser.mode != Mode::Browse {
            return menu;
        }
        let count = browser.selected.len();
        let one = count == 1;
        let folder = browser.current().is_some_and(|r| r.dir);
        let repo = browser.repo.root.is_some();
        let generation = browser.generation;
        let handle = view.clone();
        let item = move |label: &'static str, key: &'static str| {
            let view = view.clone();
            PopupMenuItem::new(label).on_click(move |_, w, cx| {
                let view = view.clone();
                w.defer(cx, move |w, cx| {
                    _ = view.update(cx, |this, cx| {
                        if this.generation == generation && this.mode == Mode::Browse {
                            this.command(key, w, cx)
                        }
                    });
                });
            })
        };
        let mut menu = menu.min_w(px(222.)).action_context(browser.focus.clone());
        if count > 0 {
            if one {
                menu = menu.item(item("Open", "enter").icon(if folder {
                    I::FolderOpen
                } else {
                    I::ExternalLink
                }));
                if folder {
                    let starred = browser
                        .current()
                        .is_some_and(|r| browser.prefs.stars.contains(&r.path));
                    menu = menu
                        .item(item("Open in new tab", "open-tab"))
                        .item(
                            item(
                                if starred {
                                    "Unstar folder"
                                } else {
                                    "Star folder"
                                },
                                "star-selected",
                            )
                            .icon(I::Star),
                        )
                        .item(item("Open in new window", "window"));
                }
            }
            menu = menu
                .item(item("Open containing folder", "system"))
                .separator()
                .item(item("Cut", "cut"))
                .item(item("Copy", "copy").icon(I::Copy));
            if folder {
                menu =
                    menu.item(item("Paste into folder", "paste-in").disabled(!browser.can_paste()))
            }
            menu = menu
                .item(item("Copy path", "paths"))
                .item(item("Copy name", "names"))
                .separator()
                .item(item("Rename", "f2").disabled(!one || browser.busy))
                .item(item("Move to Trash…", "delete").disabled(browser.busy));
        } else {
            menu = menu
                .item(
                    item("New folder…", "folder")
                        .icon(I::Folder)
                        .disabled(browser.busy),
                )
                .item(
                    item("New file…", "file")
                        .icon(I::File)
                        .disabled(browser.busy),
                )
                .item(item("Paste", "paste").disabled(!browser.can_paste()))
                .separator()
                .item(item("Select all", "all").disabled(browser.visible.is_empty()))
                .item(item("Filter names…", "find").icon(I::Search))
                .item(item("Show hidden files", "hidden").checked(browser.hidden))
                .item(item("Refresh", "f5"))
                .separator()
                .item(item("Open in new window", "window"))
                .item(item("Open in system file manager", "system"))
                .item(item("Copy folder path", "paths"));
        }
        let changed = browser.changed;
        let active = browser.sort;
        let descending = browser.descending;
        let layout = browser.layout;
        let programs = browser.apps.clone();
        let target = browser
            .current()
            .map(|r| r.path.clone())
            .unwrap_or_else(|| browser.folder.clone());
        let open_folder = folder || count == 0;
        if count <= 1
            && programs.iter().any(|p| {
                p.target == apps::Target::Both || (p.target == apps::Target::Folder) == open_folder
            })
        {
            let handle = handle.clone();
            menu = menu.submenu_with_icon(
                Some(Icon::new(I::ExternalLink)),
                "Open with",
                window,
                cx,
                move |mut menu, _, _| {
                    for program in &programs {
                        if program.target != apps::Target::Both
                            && (program.target == apps::Target::Folder) != open_folder
                        {
                            continue;
                        }
                        let program = program.clone();
                        let target = target.clone();
                        let handle = handle.clone();
                        let name = program.name;
                        let icon = program.icon.clone();
                        menu = menu.item(
                            PopupMenuItem::element(move |_, _| {
                                row()
                                    .gap_2()
                                    .child(if let Some(icon) = &icon {
                                        img(icon.clone()).size(px(18.)).into_any_element()
                                    } else {
                                        Icon::new(I::ExternalLink).small().into_any_element()
                                    })
                                    .child(name)
                            })
                            .on_click(move |_, _, cx| {
                                let result = program.open(&target);
                                _ = handle.update(cx, |this, cx| {
                                    match result {
                                        Ok(()) => this.remember(target.clone(), false, cx),
                                        Err(e) => this.message = e.to_string(),
                                    }
                                    cx.notify()
                                });
                            }),
                        );
                    }
                    menu
                },
            );
        }
        #[cfg(windows)]
        {
            menu = menu.item(item("Windows menu…", "windows-menu").icon(I::Menu));
        }
        let sort_item = item.clone();
        menu = menu
            .separator()
            .submenu("View", window, cx, move |mut menu, _, _| {
                for choice in Layout::ALL.into_iter().rev() {
                    let handle = handle.clone();
                    menu = menu.item(
                        PopupMenuItem::new(choice.label())
                            .checked(choice == layout)
                            .on_click(move |_, w, cx| {
                                _ = handle.update(cx, |this, cx| this.change_layout(choice, w, cx));
                            }),
                    );
                }
                menu
            })
            .submenu("Sort by", window, cx, move |mut menu, _, _| {
                for ((sort, label), key) in Sort::COLUMNS.into_iter().zip([
                    "sort-name",
                    "sort-git",
                    "sort-type",
                    "sort-modified",
                    "sort-size",
                ]) {
                    menu = menu.item(sort_item(label, key).checked(active == sort));
                }
                menu.separator()
                    .item(sort_item("Ascending", "asc").checked(!descending))
                    .item(sort_item("Descending", "desc").checked(descending))
            });
        if repo {
            let git_item = item.clone();

            menu = menu.submenu("Git", window, cx, move |menu, _, _| {
                menu.item(git_item("Go to repository root", "root"))
                    .item(git_item("Local branches…", "branches"))
                    .item(git_item("Show changes only", "git").checked(changed))
                    .item(git_item("Refresh status", "f5"))
            });
        }
        menu.separator()
            .item(item("Properties", "properties").icon(I::Info))
    }

    #[cfg(windows)]
    pub(super) fn properties(&self, _w: &mut Window, cx: &mut Context<Self>) {
        let paths = if self.selected.is_empty() {
            vec![self.folder.clone()]
        } else {
            self.paths()
        };
        self.shell_dialog(
            move || shell::properties(&paths).map_err(|e| e.to_string()),
            cx,
        );
    }

    #[cfg(windows)]
    pub(super) fn shell_dialog(
        &self,
        run: impl FnOnce() -> Result<(), String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = tx.send_blocking(run());
        });
        cx.spawn(async move |view, cx| {
            if let Ok(Err(error)) = rx.recv().await {
                _ = view.update(cx, |this, cx| {
                    this.message = error;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    #[cfg(not(windows))]
    pub(super) fn properties(&self, w: &mut Window, cx: &mut Context<Self>) {
        let title = if self.selected.len() > 1 {
            format!("{} selected items", self.selected.len())
        } else {
            "Properties".to_owned()
        };
        let detail = if let Some(r) = self.current() {
            let mut detail = r.path.display().to_string();
            if let Some(bytes) = r.bytes {
                detail.push_str(&format!("\n{bytes} bytes"))
            }
            if r.dir {
                detail.push_str("\nFolder")
            }
            if r.hidden {
                detail.push_str("\nHidden")
            }
            if let Some(time) = r.modified {
                detail.push_str(&format!("\nModified {}", self.prefs.modified(time)))
            }
            if let Some(status) = self.repo.changes.get(&r.name) {
                detail.push_str(&format!("\nGit · {status}"))
            }
            detail
        } else {
            let rows = self
                .visible
                .iter()
                .enumerate()
                .filter(|(i, _)| self.selected.is_empty() || self.selected.contains(i))
                .map(|(_, i)| self.rows.entry(*i));
            let (mut folders, mut files, mut bytes) = (0, 0, 0u64);
            for r in rows {
                if r.dir {
                    folders += 1
                } else {
                    files += 1;
                    bytes = bytes.saturating_add(r.bytes.unwrap_or_default())
                }
            }
            format!(
                "{}\n{folders} folders · {files} files\n{} in listed files",
                self.folder.display(),
                self.prefs.size(bytes)
            )
        };
        let _answer = w.prompt(PromptLevel::Info, &title, Some(&detail), &["OK"], cx);
    }
}
