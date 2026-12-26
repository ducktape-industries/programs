use super::*;

#[derive(Default, Serialize, Deserialize)]
struct Paper {
    heard: Vec<String>,
}

impl View for Paper {
    const NAME: &'static str = "Paper";
}

impl Paper {
    fn hears<E: 'static>(
        what: &'static str,
        cx: &mut Context<Self>,
    ) -> impl Fn(&E, &mut Window, &mut crate::App) + 'static + use<E> {
        cx.listener(move |paper: &mut Self, _: &E, _, cx| {
            paper.heard.push(what.to_owned());
            cx.notify();
        })
    }
}

impl Render for Paper {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let left = crate::MouseButton::Left;
        let region = |name: &'static str| crate::div().id(name).role(Role::Group).aria_label(name);
        let tool = |name: &'static str, cx: &mut Context<Self>| {
            crate::div()
                .id(name)
                .role(Role::Button)
                .aria_label(name)
                .focusable()
                .on_click(Self::hears::<ClickEvent>("the click", cx))
                .consumes_click()
        };
        region("desk")
            .on_mouse_down(left, Self::hears("the desk's down", cx))
            .child(
                region("sheet")
                    .on_mouse_down(left, Self::hears("the sheet's down", cx))
                    .on_mouse_up(left, Self::hears("the sheet's up", cx))
                    .on_mouse_down_out(Self::hears("a down off the sheet", cx))
                    .on_mouse_up_out(left, Self::hears("an up off the sheet", cx)),
            )
            .child(region("open bar").child(tool("lets through", cx)))
            .child(
                region("closed bar")
                    .block_mouse_except_scroll()
                    .child(tool("keeps", cx)),
            )
    }
}

fn heard_of(cx: &mut TestAppContext, paper: &crate::Entity<Paper>, tool: &str) -> Vec<String> {
    cx.simulate_press_over("sheet", tool);
    cx.update(paper, |paper, _, cx| {
        cx.notify();
        std::mem::take(&mut paper.heard)
    })
}

#[test]
fn what_is_drawn_behind_a_control_hears_its_press_unless_the_control_blocks_the_mouse() {
    let mut cx = TestAppContext::new();
    let paper = cx.open::<Paper>();
    assert_eq!(
        heard_of(&mut cx, &paper, "lets through"),
        ["the sheet's down", "the desk's down", "the click"]
    );
    assert_eq!(
        heard_of(&mut cx, &paper, "keeps"),
        ["an up off the sheet", "the click"]
    );
}
