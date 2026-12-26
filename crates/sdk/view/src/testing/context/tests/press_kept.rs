use super::*;

#[derive(Default, Serialize, Deserialize)]
struct Strip {
    heard: Vec<String>,
}

impl View for Strip {
    const NAME: &'static str = "Strip";
}

impl Strip {
    fn hears<E: 'static>(
        what: &'static str,
        cx: &mut Context<Self>,
    ) -> impl Fn(&E, &mut Window, &mut crate::App) + 'static + use<E> {
        cx.listener(move |strip: &mut Self, _: &E, _, cx| {
            strip.heard.push(what.to_owned());
            cx.notify();
        })
    }
}

impl Render for Strip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let left = crate::MouseButton::Left;
        let control = |name: &'static str| {
            crate::div()
                .id(name)
                .role(Role::Button)
                .aria_label(name)
                .focusable()
        };
        let keeps = control("keeps")
            .on_click(Self::hears::<ClickEvent>("the click", cx))
            .consumes_click()
            .on_mouse_up(left, Self::hears("its own up", cx));
        let lets_out = control("lets out").on_click(Self::hears::<ClickEvent>("the click", cx));
        crate::div()
            .id("strip")
            .role(Role::Group)
            .aria_label("Strip")
            .capture_any_mouse_up(Self::hears("the up before it", cx))
            .on_mouse_up(left, Self::hears("the up around it", cx))
            .child(keeps)
            .child(lets_out)
    }
}

#[test]
fn a_press_whose_click_is_consumed_comes_up_only_for_who_hears_it_first() {
    let mut cx = TestAppContext::new();
    let strip = cx.open::<Strip>();
    cx.simulate_press("keeps");
    cx.update(&strip, |strip, _, cx| {
        assert_eq!(strip.heard, ["the up before it", "the click"]);
        strip.heard.clear();
        cx.notify();
    });
    cx.simulate_press("lets out");
    cx.update(&strip, |strip, _, _| {
        assert_eq!(
            strip.heard,
            ["the up before it", "the up around it", "the click"]
        );
    });
}

#[test]
fn an_up_that_ends_a_drag_goes_as_far_as_the_click_it_makes_lets_it() {
    let mut cx = TestAppContext::new();
    let strip = cx.open::<Strip>();
    for (down, up, heard) in [
        ("keeps", "keeps", &["the up before it"][..]),
        (
            "keeps",
            "lets out",
            &["the up before it", "the up around it"],
        ),
        (
            "lets out",
            "keeps",
            &["the up before it", "its own up", "the up around it"],
        ),
    ] {
        cx.simulate_mouse_down(down, crate::MouseDownEvent::default());
        cx.simulate_mouse_up(up, crate::MouseUpEvent::default());
        cx.update(&strip, |strip, _, cx| {
            assert_eq!(strip.heard, heard, "from {down} to {up}");
            strip.heard.clear();
            cx.notify();
        });
    }
}
