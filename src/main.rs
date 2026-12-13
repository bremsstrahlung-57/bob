#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod apps;
mod files;
mod menu;
#[cfg(windows)]
mod shell;
mod views;
use files::Sort;
use gpui_component::menu::ContextMenuExt;
use views::Layout;
#[cfg(test)]
mod tests;

use files::{Entry, Repo};
use gpui::{prelude::*, *};
use gpui_component::{
    Icon, IconName as I, Root, Sizable, Theme, ThemeMode,
    input::{Input, InputEvent, InputState},
};
use std::{fs, io, path::PathBuf};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Browse,
    Find,
    Go,
    Folder,
    File,
    Rename,
    Trash,
}

struct Browser {
    folder: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    places: Vec<(String, PathBuf)>,
    apps: Vec<apps::Program>,
    rows: Vec<Entry>,
    visible: Vec<usize>,
    selected: std::collections::BTreeSet<usize>,
    anchor: Option<usize>,
    scroll: UniformListScrollHandle,
    repo: Repo,
    generation: u64,
    loading: bool,
    busy: bool,
    layout: Layout,
    columns: usize,
    picker: bool,
    wheel: f32,
    hide_picker: Option<Task<()>>,
    sidebar: bool,
    hidden: bool,
    changed: bool,
    sort: Sort,
    descending: bool,
    mode: Mode,
    select_stem: bool,
    input: Entity<InputState>,
    focus: FocusHandle,
    query: String,
    clipboard: Option<(Vec<PathBuf>, bool)>,
    message: String,
}

impl Browser {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(
            &input,
            window,
            |this, field, event: &InputEvent, w, cx| match event {
                InputEvent::Change if this.mode == Mode::Find => {
                    this.query = field.read(cx).value().to_lowercase();
                    this.filter();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.submit(w, cx),
                InputEvent::Blur if this.mode == Mode::Rename => {
                    this.mode = Mode::Browse;
                    cx.notify()
                }
                _ => {}
            },
        )
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window);
        let home = std::env::home_dir().unwrap_or_default();
        let folder = std::env::args_os()
            .nth(1)
            .and_then(|p| std::path::absolute(p).ok())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or(home.clone()));
        let places = vec![
            ("Home".into(), home.clone()),
            ("Start folder".into(), folder.clone()),
        ];
        let locations = cx.background_executor().spawn(async move {
            let mut extra = Vec::new();
            for name in ["Desktop", "Downloads", "Documents", "Pictures"] {
                let p = home.join(name);
                if p.is_dir() {
                    extra.push((name.to_owned(), p))
                }
            }
            #[cfg(not(windows))]
            extra.push(("Filesystem".into(), "/".into()));
            #[cfg(windows)]
            for letter in 'A'..='Z' {
                let drive = format!("{letter}:\\");
                if std::path::Path::new(&drive).is_dir() {
                    extra.push((drive.clone(), drive.into()))
                }
            }
            extra
        });
        cx.spawn(async move |view, cx| {
            let extra = locations.await;
            view.update(cx, |this, cx| {
                this.places.extend(extra);
                cx.notify();
            })
            .ok();
        })
        .detach();
        let programs = cx.background_executor().spawn(async { apps::discover() });
        cx.spawn(async move |this, cx| {
            let apps = programs.await;
            _ = this.update(cx, |this, cx| {
                this.apps = apps;
                cx.notify()
            });
        })
        .detach();
        let mut this = Self {
            apps: Vec::new(),
            folder,
            places,
            back: vec![],
            forward: vec![],
            rows: vec![],
            visible: vec![],
            selected: Default::default(),
            anchor: None,
            scroll: Default::default(),
            repo: Default::default(),
            generation: 0,
            loading: false,
            busy: false,
            layout: Layout::Details,
            columns: 1,
            picker: false,
            wheel: 0.,
            hide_picker: None,
            sidebar: true,
            hidden: false,
            changed: false,
            sort: Sort::Name,
            descending: false,
            mode: Mode::Browse,
            select_stem: false,
            input,
            focus,
            query: String::new(),
            clipboard: None,
            message: String::new(),
        };
        this.reload(cx);
        this
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let id = self.generation;
        self.loading = true;
        self.repo = Repo::default();
        let old = std::mem::take(&mut self.rows);
        self.filter();
        let path = self.folder.clone();
        let scan = cx.background_executor().spawn(async move {
            drop(old);
            files::scan(&path)
        });
        cx.spawn(async move |view, cx| {
            let result = scan.await;
            view.update(cx, |this, cx| {
                // fixed: a slow folder can finish after the user has left it.
                if this.generation != id {
                    return;
                }
                this.loading = false;
                match result {
                    Ok(rows) => {
                        this.rows = rows;
                        this.filter();
                    }
                    Err(e) => this.message = e.to_string(),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        let path = self.folder.clone();
        let git = cx
            .background_executor()
            .spawn(async move { files::status(&path) });
        cx.spawn(async move |view, cx| {
            let result = git.await;
            view.update(cx, |this, cx| {
                if this.generation != id {
                    return;
                }
                match result {
                    Ok(repo) => this.repo = repo,
                    Err(e) => this.repo.branch = format!("Git unavailable · {e}"),
                }
                if this.changed {
                    this.filter()
                } else if this.sort == Sort::Git {
                    this.reorder()
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn filter(&mut self) {
        self.visible.clear();
        self.visible.extend(files::matching(
            &self.rows,
            &self.query,
            self.hidden,
            self.changed.then_some(&self.repo),
        ));
        self.sort
            .order(&mut self.visible, &self.rows, &self.repo, self.descending);
        self.selected.clear();
        self.anchor = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    fn reorder(&mut self) {
        let selected: std::collections::HashSet<_> =
            self.selected.iter().map(|&i| self.visible[i]).collect();
        let anchor = self.anchor.map(|i| self.visible[i]);
        self.filter();
        if selected.is_empty() {
            return;
        }
        for (i, row) in self.visible.iter().enumerate() {
            if selected.contains(row) {
                self.selected.insert(i);
            }
            if Some(*row) == anchor {
                self.anchor = Some(i);
            }
        }
        if let Some(i) = self.anchor {
            self.scroll
                .scroll_to_item(i / self.columns, ScrollStrategy::Center)
        }
    }

    fn current(&self) -> Option<&Entry> {
        if self.selected.len() != 1 {
            return None;
        }
        self.selected.first().map(|&i| &self.rows[self.visible[i]])
    }

    fn paths(&self) -> Vec<PathBuf> {
        self.selected
            .iter()
            .map(|&i| self.rows[self.visible[i]].path.clone())
            .collect()
    }

    fn select(&mut self, i: usize, range: bool, toggle: bool) {
        if !toggle {
            self.selected.clear();
        }
        if range {
            let start = self.anchor.unwrap_or(i);
            self.selected.extend(start.min(i)..=start.max(i));
        } else {
            if !self.selected.insert(i) {
                self.selected.remove(&i);
            }
            self.anchor = Some(i);
        }
    }

    fn navigate(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if path != self.folder {
            self.back.push(self.folder.clone());
            self.forward.clear();
        }
        self.visit(path, cx);
    }

    fn visit(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.folder = path;
        self.message.clear();
        self.query.clear();
        self.mode = Mode::Browse;
        self.changed = false;
        self.reload(cx);
    }

    fn run(
        &mut self,
        job: impl FnOnce() -> io::Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.message.clear();
        let task = cx.background_executor().spawn(async move { job() });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            view.update(cx, |this, cx| {
                this.busy = false;
                this.message = match result {
                    Ok(()) => "Done".into(),
                    Err(e) => e.to_string(),
                };
                this.reload(cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        if let Some(r) = self.current() {
            let path = r.path.clone();
            if r.dir {
                self.navigate(path, cx)
            } else if let Err(e) = open::that_detached(path) {
                self.message = e.to_string()
            }
        }
    }

    fn prompt(&mut self, mode: Mode, w: &mut Window, cx: &mut Context<Self>) {
        if (mode == Mode::Trash && self.selected.is_empty())
            || (mode == Mode::Rename && self.current().is_none())
            || (self.busy && !matches!(mode, Mode::Find | Mode::Go))
        {
            return;
        }
        self.picker = false;
        self.mode = mode;
        let value = match mode {
            Mode::Go => self.folder.display().to_string(),
            Mode::Rename => self.current().unwrap().name.clone(),
            Mode::Find => self.query.clone(),
            _ => String::new(),
        };
        if mode == Mode::Rename {
            let r = self.current().unwrap();
            let stem = if r.dir {
                &r.name
            } else {
                r.path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&r.name)
            };
            let end = stem.chars().count() as u32;
            self.scroll.scroll_to_item(
                *self.selected.first().unwrap() / self.columns,
                ScrollStrategy::Center,
            );
            self.input.update(cx, |input, cx| {
                input.set_value(value, w, cx);
                input.set_cursor_position(gpui_component::input::Position::new(0, end), w, cx);
            });
            self.select_stem = true;
        } else if mode == Mode::Trash {
            self.focus.focus(w)
        } else {
            self.input.update(cx, |input, cx| {
                input.set_value(value, w, cx);
                input.focus(w, cx);
            })
        }
        cx.notify();
    }

    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let value = self.input.read(cx).value().to_string();
        let mode = self.mode;
        self.focus.focus(w);
        self.mode = Mode::Browse;
        if mode == Mode::Rename && self.current().is_none_or(|r| r.name == value) {
            cx.notify();
            return;
        }
        let parent = self.folder.clone();
        let source = self.current().map(|r| r.path.clone());
        match mode {
            Mode::Find => {
                if !self.visible.is_empty() {
                    self.select(0, false, false)
                }
            }
            Mode::Go => self.navigate(parent.join(value), cx),
            Mode::Folder | Mode::File | Mode::Rename => self.run(
                move || {
                    let path = files::destination(&parent, &value)?;
                    match mode {
                        Mode::Folder => fs::create_dir(path),
                        Mode::File => fs::File::create_new(path).map(drop),
                        _ => renamore::rename_exclusive(
                            source.ok_or_else(|| io::Error::other("Select an item"))?,
                            path,
                        ),
                    }
                },
                cx,
            ),
            Mode::Trash => {
                let paths = self.paths();
                if !paths.is_empty() {
                    self.run(
                        move || trash::delete_all(paths).map_err(io::Error::other),
                        cx,
                    )
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn command(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.picker {
            self.picker = false;
            cx.notify();
            if key == "escape" {
                return;
            }
        }
        if self.mode != Mode::Browse {
            match key {
                "enter" => self.submit(w, cx),
                "escape" => {
                    self.focus.focus(w);
                    if self.mode == Mode::Find {
                        self.query.clear();
                        self.filter()
                    }
                    self.mode = Mode::Browse;
                }
                _ => {}
            }
            cx.notify();
            return;
        }
        self.focus.focus(w);
        self.message.clear();
        match key {
            "sidebar" => self.sidebar = !self.sidebar,
            #[cfg(windows)]
            "windows-menu" => self.windows_menu(cx),
            "paths" => {
                let paths = if self.selected.is_empty() {
                    vec![self.folder.clone()]
                } else {
                    self.paths()
                };
                let text = paths
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.message = if paths.len() == 1 {
                    "Path copied".into()
                } else {
                    format!("{} paths copied", paths.len())
                };
            }
            "all" => self.selected.extend(0..self.visible.len()),
            "root" => {
                if let Some(root) = self.repo.root.clone() {
                    self.navigate(root, cx)
                }
            }
            "back" => {
                if let Some(p) = self.back.pop() {
                    self.forward.push(self.folder.clone());
                    self.visit(p, cx)
                }
            }
            "forward" => {
                if let Some(p) = self.forward.pop() {
                    self.back.push(self.folder.clone());
                    self.visit(p, cx)
                }
            }
            "backspace" => {
                if let Some(p) = self.folder.parent() {
                    self.navigate(p.to_owned(), cx)
                }
            }
            "up" | "down" | "left" | "right" if !self.visible.is_empty() => {
                let i = self.anchor.map_or(0, |i| match key {
                    "up" => i.saturating_sub(self.columns),
                    "down" => (i + self.columns).min(self.visible.len() - 1),
                    "left" => i.saturating_sub(1),
                    _ => (i + 1).min(self.visible.len() - 1),
                });
                self.select(i, false, false);
                self.scroll
                    .scroll_to_item(i / self.columns, ScrollStrategy::Center)
            }
            "enter" => self.open(cx),
            "f5" => self.reload(cx),
            "escape" => {
                self.query.clear();
                self.changed = false;
                self.filter()
            }
            "hidden" => {
                self.hidden = !self.hidden;
                self.filter()
            }
            "git" => {
                self.changed = !self.changed;
                self.filter()
            }
            "sort-name" | "sort-size" | "sort-type" | "sort-git" | "sort-modified" | "asc"
            | "desc" => {
                let sort = match key {
                    "sort-name" => Sort::Name,
                    "sort-size" => Sort::Size,
                    "sort-type" => Sort::Kind,
                    "sort-git" => Sort::Git,
                    "sort-modified" => Sort::Modified,
                    _ => self.sort,
                };
                self.descending = match key {
                    "desc" => true,
                    "asc" => false,
                    _ if sort == self.sort => !self.descending,
                    _ => matches!(sort, Sort::Size | Sort::Modified),
                };
                self.sort = sort;
                self.reorder();
            }
            "names" => {
                let names = self
                    .selected
                    .iter()
                    .map(|&i| self.rows[self.visible[i]].name.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                cx.write_to_clipboard(ClipboardItem::new_string(names));
                self.message = "Names copied".into();
            }
            "properties" => self.properties(w, cx),
            "system" => {
                if let Err(e) = open::that_detached(&self.folder) {
                    self.message = e.to_string()
                }
            }
            "window" => {
                let folder = self
                    .current()
                    .filter(|r| r.dir)
                    .map(|r| &r.path)
                    .unwrap_or(&self.folder);
                if let Err(e) = std::env::current_exe()
                    .and_then(|exe| std::process::Command::new(exe).arg(folder).spawn())
                {
                    self.message = e.to_string()
                }
            }
            "find" => self.prompt(Mode::Find, w, cx),
            "go" => self.prompt(Mode::Go, w, cx),
            "folder" => self.prompt(Mode::Folder, w, cx),
            "file" => self.prompt(Mode::File, w, cx),
            "f2" => self.prompt(Mode::Rename, w, cx),
            "delete" => self.prompt(Mode::Trash, w, cx),
            "copy" | "cut" => {
                if !self.selected.is_empty() {
                    self.clipboard = Some((self.paths(), key == "cut"))
                }
            }
            "paste" | "paste-in" if !self.busy => {
                if let Some((paths, cut)) = self.clipboard.clone() {
                    let folder = if key == "paste-in" {
                        let Some(target) = self.current().filter(|r| r.dir) else {
                            return;
                        };
                        target.path.clone()
                    } else {
                        self.folder.clone()
                    };
                    if cut {
                        self.clipboard = None;
                    }
                    self.run(
                        move || {
                            for path in paths {
                                let dest = folder.join(path.file_name().unwrap());
                                let result = if cut {
                                    renamore::rename_exclusive(&path, &dest)
                                } else {
                                    files::copy(&path, &dest)
                                };
                                result.map_err(|e| {
                                    io::Error::other(format!("Stopped at {} · {e}", path.display()))
                                })?;
                            }
                            Ok(())
                        },
                        cx,
                    )
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if self.mode != Mode::Browse && self.mode != Mode::Trash && k.key != "escape" {
            return;
        }
        let command = if k.modifiers.control || k.modifiers.platform {
            match k.key.as_str() {
                "a" => "all",
                "f" => "find",
                "l" => "go",
                "b" => "sidebar",
                "c" if k.modifiers.shift => "paths",
                "c" => "copy",
                "x" => "cut",
                "v" => "paste",
                "h" => "hidden",
                "n" if k.modifiers.shift => "folder",
                "n" => "file",
                "r" => "f5",
                _ => return,
            }
        } else if k.modifiers.alt {
            match k.key.as_str() {
                "left" => "back",
                "right" => "forward",
                "up" => "backspace",
                _ => return,
            }
        } else {
            k.key.as_str()
        };
        self.command(command, w, cx);
    }

    fn button(
        &self,
        key: &'static str,
        label: &str,
        icon: Option<I>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let active = match key {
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
            "paste" => self.clipboard.is_none() || self.busy,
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
        let r = &self.rows[self.visible[i]];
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

const BG: u32 = 0x282828;
const PANEL: u32 = 0x1d2021;
const HOVER: u32 = 0x3c3836;
const SELECTED: u32 = 0x504945;
const TEXT: u32 = 0xebdbb2;
const DIM: u32 = 0xbdae93;
const AQUA: u32 = 0x8ec07c;
const GOLD: u32 = 0xfabd2f;

fn divider() -> Div {
    div().w(px(1.)).h(px(16.)).mx_1().bg(rgb(SELECTED))
}
fn row() -> Div {
    div().flex().items_center()
}
fn age(time: std::time::SystemTime) -> String {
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
fn size_label(n: u64) -> String {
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
                    self.current().map(|r| r.name.as_str()).unwrap_or("")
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
        let info = if self.busy {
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

fn main() {
    Application::new()
        .with_assets(gpui_component_assets::Assets)
        .run(|cx: &mut App| {
            gpui_component::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            let colors = &mut Theme::global_mut(cx).colors;
            colors.popover = rgb(PANEL).into();
            colors.popover_foreground = rgb(TEXT).into();
            colors.border = rgb(SELECTED).into();
            colors.list_hover = rgb(HOVER).into();
            colors.list_active = rgb(SELECTED).into();
            colors.muted_foreground = rgb(0x928374).into();
            colors.accent = rgb(HOVER).into();
            colors.accent_foreground = rgb(GOLD).into();
            colors.background = rgb(PANEL).into();
            colors.foreground = rgb(TEXT).into();
            colors.input = rgb(SELECTED).into();
            colors.caret = rgb(GOLD).into();
            colors.selection = rgb(SELECTED).into();
            colors.ring = rgb(GOLD).into();
            colors.scrollbar_thumb = rgb(0x665c54).into();
            colors.scrollbar_thumb_hover = rgb(0x928374).into();
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit()
                }
            })
            .detach();
            let bounds = Bounds::centered(None, size(px(1100.), px(720.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(760.), px(440.))),
                    ..Default::default()
                },
                |window, cx| {
                    window.set_window_title("Bob");
                    let browser = cx.new(|cx| Browser::new(window, cx));
                    cx.new(|cx| Root::new(browser, window, cx))
                },
            )
            .expect("Could not open Bob");
            cx.activate(true);
        });
}
