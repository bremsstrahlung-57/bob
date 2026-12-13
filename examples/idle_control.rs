//! Empty GPUI window for comparison with Bob in tools/idle.ps1.
use gpui::{App, AppContext, Application, Context, IntoElement, Render, Window, div};

struct Control;
impl Render for Control {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        cx.on_window_closed(|cx| cx.quit()).detach();
        cx.open_window(Default::default(), |window, cx| {
            window.set_window_title("Bob idle control");
            cx.new(|_| Control)
        })
        .unwrap();
        cx.activate(true);
    });
}
