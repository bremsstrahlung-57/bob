use super::*;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Layout {
    #[default]
    Details,
    List,
    Columns,
    Medium,
    Large,
    ExtraLarge,
}

impl Layout {
    pub const ALL: [Self; 6] = [
        Self::Details,
        Self::List,
        Self::Columns,
        Self::Medium,
        Self::Large,
        Self::ExtraLarge,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Details => "Details",
            Self::List => "List",
            Self::Columns => "Columns",
            Self::Medium => "M Icons",
            Self::Large => "L Icons",
            Self::ExtraLarge => "XL Icons",
        }
    }
    fn symbol(self) -> I {
        match self {
            Self::Details => I::GalleryVerticalEnd,
            Self::List => I::Menu,
            Self::Columns => I::PanelLeft,
            _ => I::LayoutDashboard,
        }
    }
    pub(super) fn next(self, up: bool) -> Self {
        let i = self as usize;
        Self::ALL[if up {
            (i + 1).min(Self::ALL.len() - 1)
        } else {
            i.saturating_sub(1)
        }]
    }
    pub fn columns(self, width: f32) -> usize {
        let tile = match self {
            Self::Details | Self::List => return 1,
            Self::Columns => 238.,
            Self::Medium => 116.,
            Self::Large => 152.,
            Self::ExtraLarge => 216.,
        };
        ((width / tile) as usize).max(1)
    }
    pub fn icon_size(self) -> f32 {
        match self {
            Self::Details | Self::List | Self::Columns => 16.,
            Self::Medium => 44.,
            Self::Large => 80.,
            Self::ExtraLarge => 136.,
        }
    }
}

impl Browser {
    pub(super) fn first_visible(&self) -> usize {
        let height = match self.layout {
            Layout::List => 28. - self.row_reduction(),
            Layout::Details | Layout::Columns => 32. - self.row_reduction(),
            _ => self.layout.icon_size() + 54.,
        };
        (-f32::from(self.scroll.0.borrow().base_handle.offset().y) / height) as usize * self.columns
    }
    pub(super) fn change_layout(&mut self, layout: Layout, w: &mut Window, cx: &mut Context<Self>) {
        if self.settings || self.mode != Mode::Browse {
            return;
        }
        let top = self.first_visible();
        self.layout = layout;
        self.columns = layout.columns(f32::from(w.viewport_size().width) - self.sidebar_width());
        self.scroll = UniformListScrollHandle::default();
        if !self.visible.is_empty() {
            let target = self
                .selected
                .first()
                .copied()
                .unwrap_or(top)
                .min(self.visible.len() - 1);
            self.scroll
                .scroll_to_item_strict(target / self.columns, ScrollStrategy::Top);
        }
        self.picker = false;
        self.hide_picker = None;
        cx.notify();
    }

    pub(super) fn wheel_listener(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |_, _, w, _| {
                w.on_mouse_event(move |e: &ScrollWheelEvent, phase, w, cx| {
                    if phase.capture() && (e.modifiers.control || e.modifiers.platform) {
                        _ = view.update(cx, |this, cx| this.on_wheel(e, w, cx));
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    pub(super) fn on_wheel(
        &mut self,
        e: &ScrollWheelEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(windows)]
        if self.bin.is_some() {
            return;
        }
        if self.settings
            || self.branches.is_some()
            || !(e.modifiers.control || e.modifiers.platform)
        {
            return;
        }
        let delta = match e.delta {
            ScrollDelta::Lines(p) => p.y,
            ScrollDelta::Pixels(p) => f32::from(p.y),
        };
        if delta == 0. {
            return;
        }
        cx.stop_propagation();
        w.prevent_default();
        if self.mode != Mode::Browse {
            return;
        }
        if e.delta.precise() {
            if self.wheel.signum() != delta.signum() {
                self.wheel = 0.;
            }
            self.wheel += delta;
            if self.wheel.abs() < 24. {
                return;
            }
            self.wheel = 0.;
        }
        self.change_layout(self.layout.next(delta > 0.), w, cx);
        self.picker = true;
        self.hide_picker = Some(cx.spawn(async move |this, cx| {
            Timer::after(Duration::from_millis(1300)).await;
            _ = this.update(cx, |this, cx| {
                this.picker = false;
                cx.notify()
            });
        }));
    }
    pub(super) fn view_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        let palette = self.prefs.palette();
        row()
            .id("view-toggle")
            .cursor_pointer()
            .flex_shrink_0()
            .gap_2()
            .px_2()
            .h(px(27.))
            .rounded_sm()
            .hover(|b| b.bg(rgb(palette.hover)))
            .text_color(rgb(palette.gold))
            .child(Icon::new(self.layout.symbol()).small())
            .child(self.layout.label())
            .child(Icon::new(I::ChevronUp).small())
            .on_click(cx.listener(|this, _, w, cx| {
                if this.mode == Mode::Browse {
                    this.focus.focus(w);
                    this.hide_picker = None;
                    this.picker = !this.picker;
                    cx.notify()
                }
            }))
    }

    pub(super) fn view_picker(&self, cx: &Context<Self>) -> Stateful<Div> {
        let palette = self.prefs.palette();
        div()
            .id("view-picker")
            .absolute()
            .right_2()
            .bottom(px(35.))
            .w(px(178.))
            .flex()
            .flex_col()
            .p_1()
            .occlude()
            .bg(rgb(palette.panel))
            .border_1()
            .border_color(rgb(palette.selected))
            .rounded_md()
            .shadow_lg()
            .on_hover(cx.listener(|this, hover: &bool, _, _| {
                if *hover {
                    this.hide_picker = None
                }
            }))
            .on_mouse_down_out(cx.listener(|this, e: &MouseDownEvent, w, cx| {
                let size = w.viewport_size();
                if e.position.y < size.height - px(33.) || e.position.x < size.width - px(126.) {
                    this.picker = false;
                    cx.notify();
                }
            }))
            .children(Layout::ALL.into_iter().rev().map(|layout| {
                row()
                    .id(layout.label())
                    .px_2()
                    .gap_2()
                    .h(px(31.))
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|b| b.bg(rgb(palette.hover)))
                    .when(layout == self.layout, |b| {
                        b.bg(rgb(palette.selected)).text_color(rgb(palette.gold))
                    })
                    .child(Icon::new(layout.symbol()).small())
                    .child(layout.label())
                    .child(div().flex_1())
                    .when(layout == self.layout, |b| {
                        b.child(Icon::new(I::Check).small())
                    })
                    .on_click(cx.listener(move |this, _, w, cx| this.change_layout(layout, w, cx)))
            }))
    }
}
