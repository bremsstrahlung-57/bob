#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod address;
mod apps;
#[cfg(windows)]
mod bin_view;
mod branches;
mod preferences;
#[cfg(windows)]
mod previews;
mod sidebar;
mod tabs;
use preferences::Preferences;
mod feed;
mod menu;
mod transfers;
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
    Branch,
    Browse,
    Find,
    Go,
    Folder,
    File,
    Rename,
    Trash,
}

struct Browser {
    #[cfg(windows)]
    bin: Option<bin_view::Bin>,
    #[cfg(windows)]
    bin_busy: bool,
    branches: Option<branches::Branches>,
    branch_task: Option<Task<()>>,
    prefs: Preferences,
    options: preferences::Options,
    saving: Option<Task<()>>,
    settings: bool,
    tabs: Vec<tabs::Tab>,
    active: usize,
    #[cfg(windows)]
    previews: previews::Previews,
    folder: PathBuf,
    backend: &'static dyn bob_fs_backend::Backend,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    places: Vec<(String, PathBuf)>,
    #[cfg(windows)]
    drives: Vec<bob_fs_backend::Drive>,
    #[cfg(windows)]
    drive_task: Option<Task<()>>,
    apps: Vec<apps::Program>,
    rows: bob_model::Rows,
    feed: Option<Task<()>>,
    git_status: Option<Task<()>>,
    order_id: std::sync::Arc<std::sync::atomic::AtomicU64>,
    pending_refresh: bool,
    ordering: bool,
    visible: Vec<usize>,
    selected: std::collections::BTreeSet<usize>,
    anchor: Option<usize>,
    scroll: UniformListScrollHandle,
    repo: std::sync::Arc<Repo>,
    generation: u64,
    loading: bool,
    busy: bool,
    transfers: transfers::Transfers,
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
    select_name: bool,
    address: address::Address,
    sidebar_input: Entity<InputState>,
    input: Entity<InputState>,
    focus: FocusHandle,
    query: String,
    writing_clipboard: bool,
    clipboard: Option<(Vec<PathBuf>, bool)>,
    message: String,
}

impl Browser {
    fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        home: PathBuf,
        folder: PathBuf,
        backend: &'static dyn bob_fs_backend::Backend,
    ) -> Self {
        let sidebar_input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter…"));
        cx.subscribe(&sidebar_input, |_this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                #[cfg(windows)]
                if _this.drives.is_empty() {
                    _this.refresh_drives(cx);
                }
                cx.notify();
            }
        })
        .detach();
        let input = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(
            &input,
            window,
            |this, field, event: &InputEvent, w, cx| match event {
                InputEvent::Change if this.mode == Mode::Go => this.suggest(cx),
                InputEvent::Blur if this.mode == Mode::Go => {
                    this.address = Default::default();
                    this.mode = Mode::Browse;
                    this.refresh_if_pending(cx);
                    cx.notify();
                }
                InputEvent::Change if this.mode == Mode::Find => {
                    this.query = field.read(cx).value().to_lowercase();
                    this.filter(cx);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } if this.mode == Mode::Branch => {
                    this.branch_command("enter", w, cx)
                }
                InputEvent::PressEnter { .. } => this.submit(w, cx),
                InputEvent::Blur
                    if matches!(
                        this.mode,
                        Mode::Rename | Mode::File | Mode::Folder | Mode::Find
                    ) =>
                {
                    this.mode = Mode::Browse;
                    this.refresh_if_pending(cx);
                    cx.notify()
                }
                _ => {}
            },
        )
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window);
        let places = vec![
            ("Home".into(), home.clone()),
            ("Start folder".into(), folder.clone()),
        ];
        if !cfg!(test) {
            let locations = cx.background_executor().spawn(async move {
                #[cfg(windows)]
                let extra = shell::places();
                #[cfg(not(windows))]
                let mut extra = Vec::new();
                #[cfg(not(windows))]
                for name in [
                    "Desktop",
                    "Downloads",
                    "Documents",
                    "Music",
                    "Pictures",
                    "Videos",
                ] {
                    let p = home.join(name);
                    if p.is_dir() {
                        extra.push((name.to_owned(), p))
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
        }
        let prefs = Preferences::load();
        preferences::register_default_font(cx);
        prefs.apply(cx);
        let mut this = Self {
            #[cfg(windows)]
            bin: None,
            #[cfg(windows)]
            bin_busy: false,
            branches: None,
            branch_task: None,
            options: Default::default(),
            saving: None,
            settings: false,
            active: 0,
            tabs: vec![],
            #[cfg(windows)]
            previews: previews::Previews::new(cx),
            backend,
            apps: Vec::new(),
            folder,
            places,
            #[cfg(windows)]
            drives: Vec::new(),
            #[cfg(windows)]
            drive_task: None,
            back: vec![],
            forward: vec![],
            rows: Default::default(),
            feed: None,
            git_status: None,
            order_id: Default::default(),
            pending_refresh: false,
            ordering: false,
            visible: vec![],
            selected: Default::default(),
            anchor: None,
            scroll: Default::default(),
            repo: Default::default(),
            generation: 0,
            loading: false,
            busy: false,
            transfers: Default::default(),
            layout: prefs.layout,
            columns: 1,
            picker: false,
            wheel: 0.,
            hide_picker: None,
            sidebar: !prefs.hide_sidebar,
            hidden: prefs.start_hidden,
            prefs,
            changed: false,
            sort: Sort::Name,
            descending: false,
            mode: Mode::Browse,
            select_name: false,
            address: Default::default(),
            sidebar_input,
            input,
            focus,
            query: String::new(),
            writing_clipboard: false,
            clipboard: None,
            message: String::new(),
        };
        this.load_fonts(cx);
        #[cfg(windows)]
        this.refresh_drives(cx);
        this.scan_folder(true, cx);
        this
    }

    fn refresh_if_pending(&mut self, cx: &mut Context<Self>) {
        if self.pending_refresh
            && self.branches.is_none()
            && !self.busy
            && !self.ordering
            && matches!(self.mode, Mode::Browse | Mode::Find)
        {
            self.reload(cx);
        }
    }

    fn current(&self) -> Option<Entry> {
        if self.selected.len() != 1 {
            return None;
        }
        self.selected
            .first()
            .map(|&i| self.rows.entry(self.visible[i]))
    }

    fn paths(&self) -> Vec<PathBuf> {
        self.selected
            .iter()
            .map(|&i| self.rows.entry(self.visible[i]).path)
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
        #[cfg(windows)]
        {
            self.bin = None;
        }
        self.folder = path;
        self.message.clear();
        self.query.clear();
        self.mode = Mode::Browse;
        self.changed = false;
        self.scan_folder(true, cx);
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
                this.next_transfer(cx);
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
            } else {
                self.open_file(path, cx)
            }
        }
    }

    fn open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match open::that_detached(&path) {
            Ok(()) => self.remember(path, false, cx),
            Err(e) => self.message = e.to_string(),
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
            Mode::Rename => self.current().unwrap().name.clone(),
            Mode::Find => self.query.clone(),
            Mode::Folder => "NewFolder".into(),
            Mode::File => "NewFile".into(),
            _ => String::new(),
        };
        if matches!(mode, Mode::Folder | Mode::File | Mode::Rename) {
            let end = if mode == Mode::Rename {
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
                end
            } else {
                value.chars().count() as u32
            };
            self.input.update(cx, |input, cx| {
                input.set_value(value, w, cx);
                input.set_cursor_position(gpui_component::input::Position::new(0, end), w, cx);
            });
            self.select_name = true;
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
        if self.mode == Mode::Go {
            return self.submit_address(w, cx);
        }
        let value = self.input.read(cx).value().to_string();
        let mode = self.mode;
        self.focus.focus(w);
        self.mode = Mode::Browse;
        if mode == Mode::Rename && self.current().is_none_or(|r| r.name == value) {
            self.refresh_if_pending(cx);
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
            Mode::Folder | Mode::File | Mode::Rename => self.run(
                move || {
                    let path = bob_jobs::destination(&parent, &value)?;
                    match mode {
                        Mode::Folder => fs::create_dir(path),
                        Mode::File => fs::File::create_new(path).map(drop),
                        _ => bob_jobs::rename(
                            &source.ok_or_else(|| io::Error::other("Select an item"))?,
                            &path,
                        ),
                    }
                },
                cx,
            ),
            Mode::Trash => {
                let paths = self.paths();
                if !paths.is_empty() {
                    self.queue_trash(paths, cx)
                }
            }
            _ => {}
        }
        self.refresh_if_pending(cx);
        cx.notify();
    }

    fn can_paste(&self) -> bool {
        !self.writing_clipboard && (cfg!(windows) || self.clipboard.is_some())
    }

    fn command(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.branches.is_some() {
            self.branch_command(key, w, cx);
            return;
        }
        if self.settings {
            self.setting(key, cx);
            return;
        }
        if self.transfers.command(key) {
            cx.notify();
            return;
        }
        if self.picker {
            self.picker = false;
            cx.notify();
            if key == "escape" {
                return;
            }
        }
        #[cfg(windows)]
        if self.bin.is_some()
            && !matches!(
                key,
                "sidebar" | "settings" | "new-tab" | "prev-tab" | "next-tab" | "close-tab"
            )
        {
            self.bin_command(key, w, cx);
            return;
        }
        if self.mode != Mode::Browse {
            match key {
                "enter" => self.submit(w, cx),
                "escape" => {
                    self.address = Default::default();
                    self.focus.focus(w);
                    if self.mode == Mode::Find {
                        self.query.clear();
                        self.filter(cx)
                    }
                    self.mode = Mode::Browse;
                }
                _ => {}
            }
            self.refresh_if_pending(cx);
            cx.notify();
            return;
        }
        self.focus.focus(w);
        self.message.clear();
        match key {
            "settings" => self.settings = true,
            "branches" => self.show_branches(cx),
            "star" => self.toggle_star(self.folder.clone(), cx),
            "star-selected" => {
                if let Some(entry) = self.current().filter(|r| r.dir) {
                    self.toggle_star(entry.path, cx)
                }
            }
            "new-tab" => self.new_tab(self.folder.clone(), cx),
            "open-tab" => {
                if let Some(entry) = self.current().filter(|r| r.dir) {
                    self.new_tab(entry.path, cx)
                }
            }
            "close-tab" => self.close_tab(self.active, cx),
            "next-tab" => self.switch_tab((self.active + 1) % (self.tabs.len() + 1), cx),
            "prev-tab" => {
                self.switch_tab((self.active + self.tabs.len()) % (self.tabs.len() + 1), cx)
            }
            "sidebar" => {
                self.sidebar = !self.sidebar;
                #[cfg(windows)]
                if self.sidebar {
                    self.refresh_drives(cx);
                }
            }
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
            "f5" => {
                #[cfg(windows)]
                self.refresh_drives(cx);
                self.reload(cx)
            }
            "escape" => {
                self.query.clear();
                self.changed = false;
                self.filter(cx)
            }
            "hidden" => {
                self.hidden = !self.hidden;
                self.filter(cx)
            }
            "git" => {
                self.changed = !self.changed;
                self.filter(cx)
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
                self.reorder(cx);
            }
            "names" => {
                let names = self
                    .selected
                    .iter()
                    .map(|&i| self.rows.entry(self.visible[i]).name)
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
                    .map(|r| r.path)
                    .unwrap_or_else(|| self.folder.clone());
                if let Err(e) = std::env::current_exe()
                    .and_then(|exe| std::process::Command::new(exe).arg(folder).spawn())
                {
                    self.message = e.to_string()
                }
            }
            "find" => self.prompt(Mode::Find, w, cx),
            "go" => self.start_address(w, cx),
            "folder" => self.prompt(Mode::Folder, w, cx),
            "file" => self.prompt(Mode::File, w, cx),
            "f2" => self.prompt(Mode::Rename, w, cx),
            "delete" => self.prompt(Mode::Trash, w, cx),
            "copy" | "cut" if !self.writing_clipboard && !self.selected.is_empty() => {
                let paths = self.paths();
                let cut = key == "cut";
                #[cfg(not(windows))]
                {
                    self.clipboard = Some((paths, cut));
                }
                #[cfg(windows)]
                {
                    self.writing_clipboard = true;
                    let write = cx.background_executor().spawn(async move {
                        shell::clipboard::write(&paths, cut).map(|_| paths.len())
                    });
                    cx.spawn(async move |view, cx| {
                        let result = write.await;
                        _ = view.update(cx, |this, cx| {
                            this.writing_clipboard = false;
                            this.message = match result {
                                Ok(n) => {
                                    format!("{} {n} item(s)", if cut { "Cut" } else { "Copied" })
                                }
                                Err(error) => format!("Clipboard unavailable · {error}"),
                            };
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            "paste" | "paste-in" if self.can_paste() => {
                let folder = if key == "paste-in" {
                    let Some(target) = self.current().filter(|r| r.dir) else {
                        return;
                    };
                    target.path.clone()
                } else {
                    self.folder.clone()
                };
                self.paste(folder, cx);
            }
            "undo" => self.history(true, cx),
            "redo" => self.history(false, cx),
            _ => {}
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let _key = bob_core::trace::span("key");
        let k = &event.keystroke;
        #[cfg(windows)]
        if self.bin_input_focused(w, cx) {
            if k.key == "escape" || k.key == "enter" {
                self.bin_command(&k.key, w, cx);
            }
            return;
        }
        if self.sidebar_input.focus_handle(cx).is_focused(w) {
            if k.key == "escape" {
                self.sidebar_input
                    .update(cx, |input, cx| input.set_value("", w, cx));
                self.focus.focus(w);
            }
            return;
        }
        if self.mode != Mode::Browse && self.mode != Mode::Trash && k.key != "escape" {
            return;
        }
        let command = if k.modifiers.control || k.modifiers.platform {
            match k.key.as_str() {
                "t" => "new-tab",
                "w" => "close-tab",
                "tab" if k.modifiers.shift => "prev-tab",
                "tab" => "next-tab",
                "d" => "star",
                "," => "settings",
                "a" => "all",
                "f" => "find",
                "l" => "go",
                "b" => "sidebar",
                "c" if k.modifiers.shift => "paths",
                "c" => "copy",
                "x" => "cut",
                "v" => "paste",
                "z" if k.modifiers.shift => "redo",
                "z" => "undo",
                "y" => "redo",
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
    if let Err(error) = bob_jobs::recover() {
        eprintln!("Transfer recovery: {error}")
    }
    let trace = bob_core::trace::start();
    let home = std::env::home_dir().unwrap_or_default();
    let folder = std::env::args_os()
        .nth(1)
        .and_then(|p| std::path::absolute(p).ok())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or(home.clone()));
    Application::new()
        .with_assets(gpui_component_assets::Assets)
        .run(move |cx: &mut App| {
            gpui_component::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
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
                    let browser = cx.new(|cx| {
                        Browser::new(window, cx, home, folder, bob_fs_backend::default_backend())
                    });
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
