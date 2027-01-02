//! The network's profile on desktop and phone, under a head that names the network, and with none in a frame.
use super::*;
use view::design::{Nav, space};

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        if self.is_framed {
            return div()
                .id("profile")
                .relative()
                .w_full()
                .max_h_full()
                .overflow_y_scroll()
                .text_color(theme.foreground)
                .children(self.logo.clone())
                .into_any_element();
        }
        let name = self.logo.as_ref().map(|logo| logo.read(Logo::network));
        let name = name.unwrap_or_default();
        let body = div()
            .id("profile")
            .relative()
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_start()
            .p(space::BLOCK)
            .gap(space::BLOCK)
            .bg(theme.background)
            .text_color(theme.foreground);
        if ladder.touch {
            return design::page(
                "profile-page",
                say!(network_logo),
                Nav::Child,
                &ladder,
                &theme,
            )
            .caption(name)
            .child(body.children(self.logo.clone()))
            .into_any_element();
        }
        let head = div()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(design::quiet(name, &theme))
            .child(design::heading(
                "profile-title",
                say!(network_logo),
                1,
                &theme,
            ));
        body.child(head)
            .children(self.logo.clone())
            .into_any_element()
    }
}
