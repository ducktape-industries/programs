//! A control its view gives no name is called by the words it shows, so it shows some.
use super::*;

#[derive(Default, Serialize, Deserialize)]
struct Send {
    is_hiding_its_words: bool,
}

impl View for Send {
    const NAME: &'static str = "Send";
}

impl Render for Send {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let words = match self.is_hiding_its_words {
            true => div().invisible(),
            false => div(),
        };
        div()
            .id("send")
            .role(crate::Role::Button)
            .focusable()
            .tab_index(0)
            .on_click(|_, _, _| {})
            .child(words.child("Send"))
            .child(div().invisible().child("0"))
    }
}

#[test]
fn a_control_may_hold_unseen_words_beside_those_it_shows() {
    let mut cx = TestAppContext::new();
    cx.open::<Send>();
    assert!(cx.has_text("Send"));
}

#[test]
#[should_panic(expected = "every word of a control is drawn `invisible()`")]
fn a_control_that_shows_no_words_fails_a_views_test() {
    let mut cx = TestAppContext::new();
    cx.open_dressed::<Send>(|send| send.is_hiding_its_words = true);
}
