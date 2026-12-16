use super::*;

#[derive(Default, Serialize, Deserialize)]
struct Board {
    discarded: usize,
    committed: usize,
}

impl View for Board {
    const NAME: &'static str = "Board";
}

impl Render for Board {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::div()
            .id("paper")
            .role(Role::Document)
            .aria_label("Paper")
            .focusable()
            .on_aux_click(|_, _, _| {})
            .on_mouse_up(
                crate::MouseButton::Left,
                cx.listener(|board, _, _, cx| {
                    board.committed += 1;
                    cx.notify();
                }),
            )
            .on_press_cancel(cx.listener(|board, _, _, cx| {
                board.discarded += 1;
                cx.notify();
            }))
    }
}

#[test]
fn cancelling_a_press_never_runs_its_release_listener() {
    let mut cx = TestAppContext::new();
    let board = cx.open::<Board>();
    cx.simulate_press_cancel("paper");
    cx.update(&board, |value, _, _| {
        assert_eq!(value.discarded, 1);
        assert_eq!(value.committed, 0);
    });
}
