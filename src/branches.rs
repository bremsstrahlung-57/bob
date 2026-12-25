use super::*;
use bob_fs_backend::BranchAction::{self, *};

#[derive(Default)]
pub(super) struct Branches {
    list: Vec<(String, bool)>,
    delete: Option<String>,
    error: String,
    loading: bool,
}

impl Browser {
    pub(super) fn show_branches(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.repo.root.clone() else {
            return;
        };
        if self.busy || self.transfers.active() {
            self.message = "Finish the current file operation first".into();
            return;
        }
        self.branches = Some(Branches {
            loading: true,
            ..Default::default()
        });
        self.branch_task = Some(cx.spawn(async move |view, cx| {
            let list = cx
                .background_executor()
                .spawn(async move { bob_fs_backend::branches(&root) })
                .await;
            _ = view.update(cx, |this, cx| {
                if let Some(panel) = &mut this.branches {
                    panel.loading = false;
                    match list {
                        Ok(list) => panel.list = list,
                        Err(error) => panel.error = error.to_string(),
                    }
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn branch_command(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(panel) = &mut self.branches else {
            return;
        };
        match key {
            "escape" => {
                self.focus.focus(w);
                if self.mode == Mode::Branch {
                    self.mode = Mode::Browse;
                } else if panel.delete.take().is_none() {
                    self.branches = None;
                    self.branch_task = None;
                    self.refresh_if_pending(cx);
                }
            }
            "new-branch" => {
                panel.error.clear();
                self.prompt(Mode::Branch, w, cx);
            }
            "confirm-delete" => {
                if let Some(name) = panel.delete.clone() {
                    self.change_branch(Delete, name, cx)
                }
            }
            "enter" if self.mode == Mode::Branch => {
                self.focus.focus(w);
                self.change_branch(Create, self.input.read(cx).value().to_string(), cx);
            }
            _ => return,
        }
        cx.notify();
    }

    fn change_branch(&mut self, action: BranchAction, name: String, cx: &mut Context<Self>) {
        let Some(root) = self.repo.root.clone() else {
            return;
        };
        if self.busy || self.transfers.active() {
            return;
        }
        self.busy = true;
        let folder = self.folder.clone();
        self.branch_task = Some(cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    bob_fs_backend::change_branch(&root, action, &name)?;
                    Ok::<_, io::Error>((name, root, folder.is_dir()))
                })
                .await;
            _ = view.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok((name, root, folder_exists)) => {
                        this.branches = None;
                        this.mode = Mode::Browse;
                        if folder_exists {
                            this.reload(cx)
                        } else {
                            this.visit(root, cx)
                        }
                        this.message = match action {
                            Switch => format!("Switched to {name}"),
                            Create => format!("Created and switched to {name}"),
                            Delete => format!("Deleted local branch {name}"),
                        };
                    }
                    Err(error) => {
                        if let Some(panel) = &mut this.branches {
                            panel.error = error.to_string();
                            panel.delete = None;
                        }
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn branch_panel(
        &self,
        panel: &Branches,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = self.prefs.palette();
        let mut body = div().flex().flex_col().gap_2().min_h_0();
        if self.busy || panel.loading {
            body = body.child(if self.busy {
                "Updating branches…"
            } else {
                "Reading local branches…"
            });
        } else if let Some(name) = &panel.delete {
            body=body.child(format!("Delete local branch “{name}”?"))
                .child(div().text_color(rgb(p.dim)).child("Git will check whether the branch has been merged. Remote branches stay unchanged."))
                .child(row().justify_end().gap_2().child(self.button("escape","Cancel",None,cx))
                    .child(self.button("confirm-delete","Delete branch",Some(I::Delete),cx)));
        } else if self.mode == Mode::Branch {
            body = body
                .child("New branch from the current commit")
                .child(Input::new(&self.input))
                .child(
                    row()
                        .justify_end()
                        .gap_2()
                        .child(self.button("escape", "Cancel", None, cx))
                        .child(self.button("enter", "Create and switch", Some(I::Plus), cx)),
                );
        } else {
            body = body
                .child(
                    row()
                        .justify_between()
                        .child("Local branches")
                        .child(self.button("new-branch", "New branch", Some(I::Plus), cx)),
                )
                .when(panel.list.is_empty() && panel.error.is_empty(), |b| {
                    b.child("Make a first commit before creating another branch.")
                })
                .child(
                    div()
                        .id("branch-list")
                        .max_h(px(210.))
                        .overflow_y_scroll()
                        .children(panel.list.iter().enumerate().map(|(i, (name, current))| {
                            let switch = name.clone();
                            let delete = name.clone();
                            row()
                                .gap_2()
                                .h(px(36.))
                                .border_t_1()
                                .border_color(rgb(p.hover))
                                .child(
                                    row()
                                        .id(("branch", i))
                                        .h_full()
                                        .min_w_0()
                                        .flex_1()
                                        .gap_2()
                                        .when(*current, |b| {
                                            b.text_color(rgb(p.gold))
                                                .child(Icon::new(I::Check).small())
                                        })
                                        .child(div().flex_1().truncate().child(name.clone()))
                                        .when(!current, |b| {
                                            b.cursor_pointer()
                                                .hover(|b| b.bg(rgb(p.hover)))
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .text_color(rgb(p.aqua))
                                                        .child("Switch"),
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.change_branch(Switch, switch.clone(), cx)
                                                }))
                                        }),
                                )
                                .when(*current, |b| {
                                    b.child(div().text_sm().text_color(rgb(p.dim)).child("Current"))
                                })
                                .when(!current, |b| {
                                    b.child(
                                        row()
                                            .id(("delete-branch", i))
                                            .px_2()
                                            .h_full()
                                            .cursor_pointer()
                                            .hover(|b| b.bg(rgb(p.hover)))
                                            .child(Icon::new(I::Delete).small())
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(panel) = &mut this.branches {
                                                    panel.error.clear();
                                                    panel.delete = Some(delete.clone());
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                })
                        })),
                );
        }
        div()
            .id("branches")
            .absolute()
            .inset_0()
            .occlude()
            .bg(black().opacity(0.45))
            .flex()
            .justify_center()
            .items_center()
            .on_click(cx.listener(|this, _, w, cx| this.branch_command("escape", w, cx)))
            .child(
                div()
                    .id("branch-panel")
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .w(px(520.))
                    .p_4()
                    .bg(rgb(p.panel))
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(p.selected))
                    .shadow_lg()
                    .child(
                        row()
                            .mb_2()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_color(rgb(p.gold))
                                    .child(self.repo.branch.clone()),
                            )
                            .when(!self.busy, |b| {
                                b.child(self.button("escape", "", Some(I::Close), cx))
                            }),
                    )
                    .child(body)
                    .when(!panel.error.is_empty() && !self.busy, |b| {
                        b.child(
                            div()
                                .id("branch-error")
                                .overflow_y_scroll()
                                .max_h(px(74.))
                                .pt_2()
                                .text_sm()
                                .text_color(rgb(p.gold))
                                .child(panel.error.clone()),
                        )
                    }),
            )
    }
}
