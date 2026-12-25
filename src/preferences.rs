use super::*;
use std::path::Path;

const DEFAULT_FONT: &str = "IBM Plex Mono";
const SYSTEM_FONT: &str = ".SystemUIFont";

pub(super) fn register_default_font(cx: &App) {
    let bytes = include_bytes!("../assets/ibm-plex-mono/IBMPlexMono-Regular.ttf");
    _ = cx
        .text_system()
        .add_fonts(vec![std::borrow::Cow::Borrowed(bytes.as_slice())]);
}

#[cfg(test)]
mod tests {
    use super::{Layout, Preferences, fs};
    #[test]
    fn local_dates_and_size_units() {
        use chrono::TimeZone;
        let time = chrono::Local
            .with_ymd_and_hms(2026, 1, 12, 0, 15, 0)
            .unwrap()
            .into();
        let mut prefs = Preferences::default();
        assert_eq!(prefs.modified(time), crate::age(time));
        for (index, expected) in ["2026-1-12", "2026-01-12", "12/01/2026", "01/12/2026"]
            .iter()
            .enumerate()
        {
            prefs.date = index + 1;
            assert_eq!(prefs.modified(time), *expected);
        }
        assert_eq!(prefs.size(1_048_576), "1.0 MB");
        prefs.binary = true;
        assert_eq!(prefs.size(1_048_576), "1.0 MiB");
    }
    #[test]
    fn preferences_round_trip() {
        let dir = std::env::temp_dir().join(format!("bob-prefs-{}", std::process::id()));
        let path = dir.join("preferences.txt");
        let mut prefs = Preferences {
            theme: 2,
            compact: true,
            stripes: true,
            no_previews: true,
            font: 3,
            stars: vec![dir.join("Photos = Été")],
            date: 2,
            family: "Example".into(),
            font_paths: vec![dir.join("a.ttf")],
            binary: true,
            start_hidden: true,
            hide_sidebar: true,
            layout: Layout::Columns,
            collapsed: [true, false, true, true],
            recents: vec![(dir.join("New File"), false), (dir.clone(), true)],
        };
        Preferences::save(&path, prefs.encode().unwrap()).unwrap();
        assert_eq!(Preferences::read(&path).unwrap(), prefs);
        prefs.stars.clear();
        Preferences::save(&path, prefs.encode().unwrap()).unwrap();
        assert_eq!(Preferences::read(&path).unwrap(), prefs);
        fs::write(
            &path,
            "theme=Unknown\ndate=invalid\nlayout=bad\nfont_path=relative.ttf\n",
        )
        .unwrap();
        assert_eq!(Preferences::read(&path).unwrap(), Preferences::default());
        assert!(super::font_data(&dir.join("missing.ttf")).is_err());
        assert!(super::font_data(&path).is_err());
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub name: &'static str,
    pub bg: u32,
    pub panel: u32,
    pub hover: u32,
    pub selected: u32,
    pub text: u32,
    pub dim: u32,
    pub gold: u32,
    pub aqua: u32,
}

const DATES: [(&str, &str); 5] = [
    ("Relative", ""),
    ("2026-1-12", "%Y-%-m-%-d"),
    ("2026-01-12", "%Y-%m-%d"),
    ("12/01/2026 (D/M/Y)", "%d/%m/%Y"),
    ("01/12/2026 (M/D/Y)", "%m/%d/%Y"),
];

const THEMES: [Palette; 10] = [
    Palette {
        name: "Gruvbox",
        bg: 0x282828,
        panel: 0x1d2021,
        hover: 0x3c3836,
        selected: 0x504945,
        text: 0xebdbb2,
        dim: 0xbdae93,
        gold: 0xfabd2f,
        aqua: 0x8ec07c,
    },
    Palette {
        name: "Harbor",
        bg: 0x19232e,
        panel: 0x111a24,
        hover: 0x233343,
        selected: 0x304b61,
        text: 0xe2edf8,
        dim: 0xa8bfd3,
        gold: 0x70d9ff,
        aqua: 0x89e2ce,
    },
    Palette {
        name: "Pine",
        bg: 0x192521,
        panel: 0x101c19,
        hover: 0x243832,
        selected: 0x305044,
        text: 0xe4f2e8,
        dim: 0xacc6ba,
        gold: 0x87e7b8,
        aqua: 0xf2ce86,
    },
    Palette {
        name: "Plum",
        bg: 0x262130,
        panel: 0x1b1724,
        hover: 0x373047,
        selected: 0x503f62,
        text: 0xf6eafa,
        dim: 0xcdbcd9,
        gold: 0xefafff,
        aqua: 0x8de3df,
    },
    Palette {
        name: "Midnight",
        bg: 0x111523,
        panel: 0x0a0d18,
        hover: 0x202842,
        selected: 0x2e3c5c,
        text: 0xe3eaff,
        dim: 0xadbada,
        gold: 0x94abff,
        aqua: 0x6edfd2,
    },
    Palette {
        name: "Ember",
        bg: 0x261e1b,
        panel: 0x191310,
        hover: 0x392b25,
        selected: 0x54372c,
        text: 0xf9e7da,
        dim: 0xd0b3a1,
        gold: 0xffa36c,
        aqua: 0xf2d28d,
    },
    Palette {
        name: "Graphite",
        bg: 0x202124,
        panel: 0x16171a,
        hover: 0x303237,
        selected: 0x43464e,
        text: 0xf1f2f4,
        dim: 0xb9bec8,
        gold: 0xd4e1ff,
        aqua: 0x95d4ea,
    },
    Palette {
        name: "High contrast",
        bg: 0x000000,
        panel: 0x080808,
        hover: 0x242424,
        selected: 0x003f65,
        text: 0xffffff,
        dim: 0xe2e2e2,
        gold: 0xffe75a,
        aqua: 0x79ffff,
    },
    Palette {
        name: "Paper",
        bg: 0xfaf8f2,
        panel: 0xf1eee5,
        hover: 0xe8e4d9,
        selected: 0xddd4bf,
        text: 0x2e2c27,
        dim: 0x625d53,
        gold: 0x83450a,
        aqua: 0x09655c,
    },
    Palette {
        name: "Glacier",
        bg: 0xf8fbff,
        panel: 0xeaf1fa,
        hover: 0xdeeaf7,
        selected: 0xc6ddf6,
        text: 0x142a40,
        dim: 0x485f76,
        gold: 0x015597,
        aqua: 0x036558,
    },
];
impl Palette {
    pub fn light(self) -> bool {
        self.bg > 0x808080
    }
    pub fn apply(self, cx: &mut App) {
        let palette = self;
        Theme::change(
            if self.light() {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            },
            None,
            cx,
        );
        let colors = &mut Theme::global_mut(cx).colors;
        colors.popover = rgb(palette.panel).into();
        colors.popover_foreground = rgb(palette.text).into();
        colors.border = rgb(palette.selected).into();
        colors.list_hover = rgb(palette.hover).into();
        colors.list_active = rgb(palette.selected).into();
        colors.muted_foreground = rgb(palette.dim).into();
        colors.accent = rgb(palette.hover).into();
        colors.accent_foreground = rgb(palette.gold).into();
        colors.background = rgb(palette.panel).into();
        colors.foreground = rgb(palette.text).into();
        colors.input = rgb(palette.selected).into();
        colors.caret = rgb(palette.gold).into();
        colors.selection = rgb(palette.selected).into();
        colors.ring = rgb(palette.gold).into();
        colors.scrollbar_thumb = rgb(palette.selected).into();
        colors.scrollbar_thumb_hover = rgb(palette.dim).into();
    }
}

#[derive(Default, Debug, PartialEq)]
pub(super) struct Preferences {
    pub stars: Vec<PathBuf>,
    pub recents: Vec<(PathBuf, bool)>,
    theme: usize,
    pub compact: bool,
    pub stripes: bool,
    pub no_previews: bool,
    pub font: i8,
    pub family: String,
    font_paths: Vec<PathBuf>,
    date: usize,
    pub binary: bool,
    pub start_hidden: bool,
    pub hide_sidebar: bool,
    pub layout: Layout,
    pub collapsed: [bool; 4],
}

impl Preferences {
    pub fn palette(&self) -> Palette {
        THEMES[self.theme]
    }
    pub fn apply(&self, cx: &mut App) {
        self.palette().apply(cx);
        Theme::global_mut(cx).font_family = if self.family == SYSTEM_FONT
            || (!self.family.is_empty() && font_names(cx).contains(&self.family))
        {
            self.family.clone().into()
        } else {
            DEFAULT_FONT.into()
        };
    }
    pub fn modified(&self, time: std::time::SystemTime) -> String {
        if self.date == 0 {
            return age(time);
        }
        let local: chrono::DateTime<chrono::Local> = time.into();
        local.format(DATES[self.date].1).to_string()
    }
    fn file() -> io::Result<PathBuf> {
        let base = std::env::var_os(if cfg!(windows) {
            "LOCALAPPDATA"
        } else {
            "HOME"
        })
        .ok_or_else(|| io::Error::other("Missing user data directory"))?;
        Ok(PathBuf::from(base).join(".bob/preferences.txt"))
    }
    pub fn load() -> Self {
        if cfg!(test) {
            return Self::default();
        }
        Self::file()
            .and_then(|path| Self::read(&path))
            .unwrap_or_default()
    }
    fn read(path: &Path) -> io::Result<Self> {
        let mut prefs = Self::default();
        for line in fs::read_to_string(path)?.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key {
                "theme" => {
                    prefs.theme = THEMES
                        .iter()
                        .position(|p| p.name == value)
                        .unwrap_or_default()
                }
                "compact" => prefs.compact = value == "true",
                "stripes" => prefs.stripes = value == "true",
                "no_previews" => prefs.no_previews = value == "true",
                "font" => prefs.font = value.parse::<i8>().unwrap_or_default().clamp(-2, 4),
                "date" => {
                    prefs.date = DATES
                        .iter()
                        .position(|(_, fmt)| *fmt == value)
                        .unwrap_or_default()
                }
                "family" => prefs.family = value.to_string(),
                "font_path" if Path::new(value).is_absolute() => {
                    prefs.font_paths.push(value.into())
                }
                "binary" => prefs.binary = value == "true",
                "start_hidden" => prefs.start_hidden = value == "true",
                "hide_sidebar" => prefs.hide_sidebar = value == "true",
                "collapsed" => {
                    for (section, value) in prefs.collapsed.iter_mut().zip(value.split(',')) {
                        *section = value == "true";
                    }
                }
                "layout" => {
                    prefs.layout = Layout::ALL
                        .into_iter()
                        .find(|l| l.label() == value)
                        .unwrap_or_default()
                }
                "recent_dir" | "recent_file"
                    if Path::new(value).is_absolute() && prefs.recents.len() < 10 =>
                {
                    prefs.recents.push((value.into(), key == "recent_dir"))
                }
                "star" if Path::new(value).is_absolute() => prefs.stars.push(value.into()),
                _ => {}
            }
        }
        Ok(prefs)
    }
    fn encode(&self) -> io::Result<String> {
        let mut data = format!(
            "theme={}\ncompact={}\nstripes={}\nno_previews={}\nfont={}\n",
            self.palette().name,
            self.compact,
            self.stripes,
            self.no_previews,
            self.font
        );
        data.push_str(&format!(
            "date={}\nfamily={}\nbinary={}\nstart_hidden={}\nhide_sidebar={}\nlayout={}\n",
            DATES[self.date].1,
            self.family,
            self.binary,
            self.start_hidden,
            self.hide_sidebar,
            self.layout.label()
        ));
        let [starred, storage, places, recents] = self.collapsed;
        data.push_str(&format!(
            "collapsed={starred},{storage},{places},{recents}\n"
        ));
        for (key, path) in self
            .stars
            .iter()
            .map(|p| ("star", p))
            .chain(
                self.recents
                    .iter()
                    .map(|(p, dir)| (if *dir { "recent_dir" } else { "recent_file" }, p)),
            )
            .chain(self.font_paths.iter().map(|p| ("font_path", p)))
        {
            let name = path
                .to_str()
                .filter(|s| !s.contains(['\n', '\r']))
                .ok_or_else(|| io::Error::other("Cannot save this folder name"))?;
            data.push_str(&format!("{key}={name}\n"));
        }
        Ok(data)
    }
    fn save(path: &Path, data: String) -> io::Result<()> {
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, data)?;
        fs::rename(tmp, path)
    }
}

impl Browser {
    pub(super) fn save_preferences(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        let data = self.prefs.encode();
        let previous = self.saving.take();
        self.saving = Some(cx.spawn(async move |view, cx| {
            if let Some(task) = previous {
                task.await;
            }
            let result = cx
                .background_executor()
                .spawn(async move { Preferences::save(&Preferences::file()?, data?) })
                .await;
            if let Err(error) = result {
                _ = view.update(cx, |this, cx| {
                    this.message = format!("Settings could not be saved · {error}");
                    cx.notify()
                });
            }
        }));
    }
    pub(super) fn toggle_star(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Some(i) = self.prefs.stars.iter().position(|p| *p == path) {
            self.prefs.stars.remove(i);
        } else {
            self.prefs.stars.push(path);
        }
        self.save_preferences(cx);
        cx.notify();
    }
    pub(super) fn setting(&mut self, key: &str, cx: &mut Context<Self>) {
        match key {
            "escape" | "settings" => {
                if key == "settings" || self.options.dropdown.take().is_none() {
                    self.settings = false;
                    self.options.dropdown = None;
                }
                cx.notify();
                return;
            }
            "add-font" => {
                self.pick_font(cx);
                return;
            }
            "smaller" => self.prefs.font = (self.prefs.font - 1).max(-2),
            "larger" => self.prefs.font = (self.prefs.font + 1).min(4),
            "compact" => self.prefs.compact = !self.prefs.compact,
            "stripes" => self.prefs.stripes = !self.prefs.stripes,
            "previews" => self.prefs.no_previews = !self.prefs.no_previews,
            "binary" => self.prefs.binary = !self.prefs.binary,
            "start-hidden" => self.prefs.start_hidden = !self.prefs.start_hidden,
            "start-sidebar" => self.prefs.hide_sidebar = !self.prefs.hide_sidebar,
            name => {
                let Some(i) = THEMES.iter().position(|p| p.name == name) else {
                    return;
                };
                self.prefs.theme = i;
                self.prefs.apply(cx);
            }
        }
        self.options.dropdown = None;
        self.save_preferences(cx);
        cx.notify();
    }

    fn choose(&mut self, menu: Dropdown, index: usize, cx: &mut Context<Self>) {
        match menu {
            Dropdown::Theme => self.prefs.theme = index,
            Dropdown::Date => self.prefs.date = index,
            Dropdown::Layout => self.prefs.layout = Layout::ALL[index],
            Dropdown::Font => {
                self.prefs.family = match index {
                    0 => String::new(),
                    1 => SYSTEM_FONT.to_owned(),
                    _ => self.options.fonts[index - 2].clone(),
                };
                self.options.notice.clear();
            }
        }
        self.options.dropdown = None;
        self.prefs.apply(cx);
        self.save_preferences(cx);
        cx.notify();
    }

    fn choice_name(&self, menu: Dropdown, index: usize) -> &str {
        match menu {
            Dropdown::Theme => THEMES[index].name,
            Dropdown::Date => DATES[index].0,
            Dropdown::Layout => Layout::ALL[index].label(),
            Dropdown::Font if index == 0 => DEFAULT_FONT,
            Dropdown::Font if index == 1 => "System default",
            Dropdown::Font => &self.options.fonts[index - 2],
        }
    }
    fn current_choice(&self, menu: Dropdown) -> &str {
        match menu {
            Dropdown::Theme => self.prefs.palette().name,
            Dropdown::Date => DATES[self.prefs.date].0,
            Dropdown::Layout => self.prefs.layout.label(),
            Dropdown::Font => match self.prefs.family.as_str() {
                "" => DEFAULT_FONT,
                SYSTEM_FONT => "System default",
                family => family,
            },
        }
    }
    fn open_choices(&mut self, menu: Dropdown, cx: &mut Context<Self>) {
        if menu == Dropdown::Font {
            self.options.fonts = font_names(cx)
                .into_iter()
                .filter(|n| n != DEFAULT_FONT)
                .collect();
        }
        let selected = (0..self.choice_count(menu))
            .find(|&i| self.choice_name(menu, i) == self.current_choice(menu))
            .unwrap_or_default();
        self.options.scroll = UniformListScrollHandle::default();
        self.options
            .scroll
            .scroll_to_item_strict(selected, ScrollStrategy::Center);
        self.options.dropdown = Some(menu);
        cx.notify();
    }
    fn choice_count(&self, menu: Dropdown) -> usize {
        match menu {
            Dropdown::Theme => THEMES.len(),
            Dropdown::Date => DATES.len(),
            Dropdown::Layout => Layout::ALL.len(),
            Dropdown::Font => self.options.fonts.len() + 2,
        }
    }
    fn dropdown(&self, menu: Dropdown, cx: &Context<Self>) -> Div {
        let p = self.prefs.palette();
        self.setting_line(menu.label())
            .when(menu == Dropdown::Font, |b| {
                b.child(self.button("add-font", "Add font", Some(I::Plus), cx))
            })
            .child(
                row()
                    .id(menu.label())
                    .w(px(245.))
                    .h(px(30.))
                    .rounded_sm()
                    .px_2()
                    .gap_2()
                    .bg(rgb(p.hover))
                    .cursor_pointer()
                    .hover(|b| b.bg(rgb(p.selected)))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(self.current_choice(menu).to_owned()),
                    )
                    .child(Icon::new(I::ChevronDown).small())
                    .on_click(cx.listener(move |this, _, _, cx| this.open_choices(menu, cx))),
            )
    }
    fn choice_item(&self, menu: Dropdown, index: usize, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.prefs.palette();
        let name = self.choice_name(menu, index);
        let active = name == self.current_choice(menu);
        row()
            .id((menu.label(), index))
            .w_full()
            .cursor_pointer()
            .h(px(33.))
            .pl_2()
            .pr_4()
            .gap_2()
            .rounded_sm()
            .when(active, |b| b.bg(rgb(p.selected)).text_color(rgb(p.gold)))
            .hover(|b| b.bg(rgb(p.hover)))
            .when(menu == Dropdown::Theme, |b| {
                let swatch = THEMES[index];
                b.child(
                    row()
                        .bg(rgb(swatch.panel))
                        .px_1()
                        .h(px(21.))
                        .gap_1()
                        .rounded_sm()
                        .children(
                            [swatch.text, swatch.gold, swatch.aqua]
                                .map(|color| div().size(px(9.)).rounded_full().bg(rgb(color))),
                        ),
                )
            })
            .child(div().flex_1().truncate().child(name.to_owned()))
            .when(menu == Dropdown::Font && index == 0, |b| {
                b.child(div().text_sm().text_color(rgb(p.dim)).child("Default"))
            })
            .when(active, |b| b.child(Icon::new(I::Check).small()))
            .on_click(cx.listener(move |this, _, _, cx| this.choose(menu, index, cx)))
    }
    fn choices_popup(
        &self,
        menu: Dropdown,
        height: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = self.prefs.palette();
        let count = self.choice_count(menu);
        let list = uniform_list(
            "settings-choices",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|i| this.choice_item(menu, i, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(self.options.scroll.clone())
        .size_full();
        div()
            .id("choice-overlay")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .bg(black().opacity(0.38))
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.setting("escape", cx)
            }))
            .child(
                div()
                    .id("choice-panel")
                    .occlude()
                    .w(px(420.))
                    .p_2()
                    .rounded_lg()
                    .shadow_lg()
                    .border_1()
                    .border_color(rgb(p.selected))
                    .bg(rgb(p.panel))
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        row()
                            .px_2()
                            .pb_2()
                            .mb_1()
                            .border_b_1()
                            .border_color(rgb(p.hover))
                            .child(
                                div()
                                    .flex_1()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(menu.label()),
                            )
                            .child(self.button("escape", "", Some(I::Close), cx)),
                    )
                    .child(
                        div()
                            .relative()
                            .h(px((33. * count as f32).min(height - 132.).min(396.)))
                            .child(list)
                            .child(gpui_component::scroll::Scrollbar::vertical(
                                &self.options.scroll,
                            )),
                    ),
            )
    }
    fn setting_line(&self, label: &'static str) -> Div {
        row()
            .h(px(43.))
            .gap_2()
            .border_t_1()
            .border_color(rgb(self.prefs.palette().hover))
            .child(div().flex_1().child(label))
    }
    pub(super) fn settings_panel(
        &self,
        height: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = self.prefs.palette();
        let toggle = |label, key, enabled: bool| {
            self.setting_line(label).child(self.button(
                key,
                if enabled { "On" } else { "Off" },
                Some(if enabled { I::Check } else { I::Minus }),
                cx,
            ))
        };
        div()
            .id("preferences")
            .absolute()
            .inset_0()
            .occlude()
            .bg(black().opacity(0.45))
            .flex()
            .justify_center()
            .items_center()
            .on_click(cx.listener(|this, _, _, cx| this.setting("settings", cx)))
            .child(
                div()
                    .id("settings-panel")
                    .occlude()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .w(px(610.))
                    .p_4()
                    .rounded_lg()
                    .bg(rgb(p.panel))
                    .border_1()
                    .border_color(rgb(p.selected))
                    .shadow_lg()
                    .child(
                        row()
                            .mb_2()
                            .gap_2()
                            .child(Icon::new(I::Settings).small())
                            .child(
                                div()
                                    .flex_1()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Settings"),
                            )
                            .child(self.button("settings", "Done", None, cx)),
                    )
                    .child(
                        div()
                            .id("settings-scroll")
                            .overflow_y_scroll()
                            .max_h(px((height - 124.).min(560.)))
                            .child(self.dropdown(Dropdown::Theme, cx))
                            .child(self.dropdown(Dropdown::Font, cx))
                            .when(!self.options.notice.is_empty(), |b| {
                                b.child(
                                    div()
                                        .text_sm()
                                        .text_color(rgb(p.gold))
                                        .pb_2()
                                        .child(self.options.notice.clone()),
                                )
                            })
                            .child(
                                self.setting_line("Font size")
                                    .child(self.button("smaller", "", Some(I::Minus), cx))
                                    .child(
                                        div()
                                            .w(px(40.))
                                            .text_center()
                                            .child((14 + self.prefs.font).to_string()),
                                    )
                                    .child(self.button("larger", "", Some(I::Plus), cx)),
                            )
                            .child(self.dropdown(Dropdown::Date, cx))
                            .child(toggle(
                                "Binary file sizes (KiB, MiB)",
                                "binary",
                                self.prefs.binary,
                            ))
                            .child(toggle("Compact rows", "compact", self.prefs.compact))
                            .child(toggle(
                                "Alternating row colors",
                                "stripes",
                                self.prefs.stripes,
                            ))
                            .child(toggle(
                                "Image previews in icon views",
                                "previews",
                                !self.prefs.no_previews,
                            ))
                            .child(self.dropdown(Dropdown::Layout, cx))
                            .child(toggle(
                                "Show sidebar at startup",
                                "start-sidebar",
                                !self.prefs.hide_sidebar,
                            ))
                            .child(toggle(
                                "Show hidden files at startup",
                                "start-hidden",
                                self.prefs.start_hidden,
                            )),
                    ),
            )
            .when_some(self.options.dropdown, |b, menu| {
                b.child(self.choices_popup(menu, height, cx))
            })
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Dropdown {
    Theme,
    Font,
    Date,
    Layout,
}

impl Dropdown {
    fn label(self) -> &'static str {
        match self {
            Self::Theme => "Color scheme",
            Self::Date => "Modified date",
            Self::Layout => "Startup view",
            Self::Font => "Font",
        }
    }
}
#[derive(Default)]
pub(super) struct Options {
    scroll: UniformListScrollHandle,
    dropdown: Option<Dropdown>,
    fonts: Vec<String>,
    notice: String,
}

fn font_names(cx: &App) -> Vec<String> {
    cx.text_system()
        .all_font_names()
        .into_iter()
        .filter(|n| !n.starts_with(['.', '@']) && !n.contains(['\r', '\n']))
        .collect()
}

fn font_data(path: &Path) -> io::Result<Vec<u8>> {
    use std::io::Read;
    if !path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("ttf") || s.eq_ignore_ascii_case("otf"))
    {
        return Err(io::Error::other("Select a .ttf or .otf font file"));
    }
    let mut bytes = Vec::new();
    const LIMIT: u64 = 32 * 1024 * 1024;
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT as usize {
        return Err(io::Error::other("Choose a font smaller than 32 MB"));
    }
    if !bytes.starts_with(b"OTTO")
        && !bytes.starts_with(&[0, 1, 0, 0])
        && !bytes.starts_with(b"true")
    {
        return Err(io::Error::other("Invalid font file"));
    }
    Ok(bytes)
}

impl Browser {
    pub(super) fn load_fonts(&self, cx: &mut Context<Self>) {
        let paths = self.prefs.font_paths.clone();
        if paths.is_empty() {
            return;
        }
        cx.spawn(async move|view,cx|{
            for path in paths {
                let bytes=cx.background_executor().spawn(async move{font_data(&path)}).await;
                if view.update(cx,|this,cx|{
                    if bytes.and_then(|data|cx.text_system().add_fonts(vec![data.into()]).map_err(|e|io::Error::other(e.to_string()))).is_err(){
                        this.options.notice="A saved font could not be loaded. Add the font again or choose a system font.".into();
                    }
                    this.prefs.apply(cx);
                    cx.notify();
                }).is_err(){break;}
            }
        }).detach();
    }
    fn pick_font(&mut self, cx: &mut Context<Self>) {
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Add font (.ttf or .otf)".into()),
        });
        cx.spawn(async move |view, cx| {
            let result = async {
                let Some(paths) = dialog
                    .await
                    .map_err(|e| e.to_string())?
                    .map_err(|e| e.to_string())?
                else {
                    return Ok(None);
                };
                let Some(path) = paths.into_iter().next() else {
                    return Ok(None);
                };
                let bytes = cx
                    .background_executor()
                    .spawn(async move { font_data(&path).map(|data| (path, data)) })
                    .await
                    .map_err(|e| e.to_string())?;
                Ok::<_, String>(Some(bytes))
            }
            .await;
            _ = view.update(cx, |this, cx| {
                let result = result.and_then(|chosen| {
                    let Some((path, bytes)) = chosen else {
                        return Ok(());
                    };
                    let before = font_names(cx);
                    cx.text_system()
                        .add_fonts(vec![bytes.into()])
                        .map_err(|e| e.to_string())?;
                    let after = font_names(cx);
                    if let Some(name) = after.iter().find(|n| !before.contains(n)) {
                        this.prefs.family = name.clone();
                        if !this.prefs.font_paths.contains(&path) {
                            this.prefs.font_paths.push(path);
                        }
                        this.prefs.apply(cx);
                        this.save_preferences(cx);
                        this.options.notice =
                            "Font added to Bob. Keep the original font file in place.".into();
                        this.options.dropdown = None;
                    } else {
                        this.options.notice =
                            "No new font family found. Check the installed font list.".into();
                    }

                    Ok(())
                });
                if let Err(error) = result {
                    this.options.notice = error;
                }
                cx.notify();
            });
        })
        .detach();
    }
}
