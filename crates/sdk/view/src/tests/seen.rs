//! Words a person reads are never `faint`, while a mark, and a button that takes no press, may be.
use super::*;
use crate::design;

#[derive(Default, Serialize, Deserialize)]
struct Post {
    says_when: bool,
}

impl View for Post {
    const NAME: &'static str = "Post";
}

impl Render for Post {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, ladder) = (*cx.global::<Theme>(), window.ladder());
        let send = design::button("send", "Send", &ladder, &theme, |_, _, _| {});
        let faint = || div().text_color(theme.faint);
        div()
            .child(faint().child("/"))
            .child(send.enabled(false))
            .children(self.says_when.then(|| faint().child("3 days ago")))
    }
}

#[test]
fn a_mark_and_a_button_that_takes_no_press_may_be_faint() {
    let mut cx = TestAppContext::new();
    cx.open::<Post>();
    assert!(cx.has_text("Send"));
}

#[test]
#[should_panic(expected = "words are drawn `faint`")]
fn faint_words_fail_a_views_test() {
    let mut cx = TestAppContext::new();
    cx.open_dressed::<Post>(|post| post.says_when = true);
}
