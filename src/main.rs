#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod apps;
mod menu;
#[cfg(windows)]
use bob_shell_integration as shell;
mod views;
use bob_model::Sort;
use gpui_component::menu::ContextMenuExt;
use views::Layout;
#[cfg(test)]
mod tests;

use bob_core::{Entry, Repo};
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
            bob_fs_backend::scan(&path)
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
            .spawn(async move { bob_fs_backend::status(&path) });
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
        let _filter = bob_core::trace::span("filter");
        self.visible.clear();
        self.visible.extend(bob_model::matching(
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
                    let path = bob_jobs::destination(&parent, &value)?;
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
                                    bob_jobs::copy(&path, &dest)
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
        let _key = bob_core::trace::span("key");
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
}
mod render;
use render::*;
fn main() {
    let trace = bob_core::trace::start();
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
    if let Some(trace) = trace {
        let _ = trace.write(io::stderr().lock());
    }
}
