//! A link's card unfolds under a message that comes while its list shows; the cards of messages read
//! with the list, and of one that has arrived, stand.
use super::linked::{Works, linking, task};
use super::writing::opened_at;
use super::*;

fn unfolds(cx: &TestAppContext, post: &str) -> bool {
    let link = cx.node(&format!("chat-message-{post}-block-0-embed-0-link"));
    let [unfolds] = link.children() else {
        panic!("one box unfolds: {link:?}")
    };
    let motion = unfolds
        .interactivity()
        .and_then(|own| own.motion.as_deref());
    motion.is_some_and(|motion| motion.enter.is_some() && motion.repeat.is_none())
}

#[test]
fn a_card_that_comes_with_its_message_unfolds_once() {
    for touch in [false, true] {
        let general = Address::of(chat::room("general"));
        let (mut cx, view, talk) = opened_at(&general);
        Works::default().serve(&mut cx);
        cx.simulate_touch(touch);
        cx.update(&view, |chat, _, cx| {
            chat.host_draws_embeds = true;
            cx.notify();
        });
        let comes = |cx: &mut TestAppContext, n: u64| {
            talk.rows.borrow_mut().push(MsgRow {
                root_key: general.root_key(),
                ..linking(row(n, 8, ""), &task(n))
            });
            moved(cx);
        };
        comes(&mut cx, 4);
        assert!(unfolds(&cx, "m4"));
        comes(&mut cx, 5);
        assert!(unfolds(&cx, "m5"));
        assert!(!unfolds(&cx, "m4"), "it has arrived");
    }
}
