//! A new post rises into its place once, the reader's own from the composer and another's a little,
//! and what already stood in the list stands.
use super::threads::list_shows;
use super::writing::opened_at;
use super::*;
use conversations::frame::Given;
use view::methods::{FrameLayout, Framing, FramingGiven};

fn general() -> Address {
    Address::of(chat::room("general"))
}

fn rises(cx: &TestAppContext, post: &str) -> Option<f32> {
    let row = cx.interactivity(&format!("chat-message-{post}-row"));
    let motion = row.motion.as_ref()?;
    assert!(motion.repeat.is_none(), "{post} comes to rest");
    let [_, below] = motion.enter.as_ref()?.pose.translate?;
    Some(below)
}

fn comes(cx: &mut TestAppContext, talk: &Talk, post: MsgRow) {
    talk.rows.borrow_mut().push(MsgRow {
        root_key: general().root_key(),
        ..post
    });
    moved(cx);
}

#[test]
fn a_post_that_comes_while_its_list_shows_rises_once() {
    for touch in [false, true] {
        let (mut cx, _view, talk) = opened_at(&general());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert_eq!(rises(&cx, "m3"), None, "read with the list");
        comes(&mut cx, &talk, row(4, 8, "a fourth"));
        assert_eq!(rises(&cx, "m4"), Some(8.));
        assert_eq!(rises(&cx, "m3"), None, "what stood stands");
        comes(&mut cx, &talk, row(5, 8, "a fifth"));
        assert_eq!(rises(&cx, "m5"), Some(8.));
        assert_eq!(rises(&cx, "m4"), None, "it has arrived");
    }
}

#[test]
fn a_post_that_left_the_screen_and_one_that_came_out_of_sight_stand() {
    let (mut cx, _view, talk) = opened_at(&general());
    comes(&mut cx, &talk, row(4, 8, "a fourth"));
    assert_eq!(rises(&cx, "m4"), Some(8.));
    list_shows(&mut cx, 0..1);
    comes(&mut cx, &talk, row(5, 8, "a fifth"));
    list_shows(&mut cx, 0..usize::MAX);
    assert_eq!(rises(&cx, "m4"), None, "it arrived before it left");
    assert_eq!(rises(&cx, "m5"), None, "the reader was above it");
}

#[test]
fn the_readers_own_post_rises_from_the_composer_and_keeps_its_row_once_delivered() {
    for touch in [false, true] {
        let (mut cx, _view, talk) = opened_at(&general());
        cx.simulate_touch(touch);
        cx.host().stream::<FramingGiven>().send(Framing {
            layout: FrameLayout::Fill,
            given: borsh::to_vec(&Given::default()).unwrap(),
            hears: false,
        });
        cx.run_until_parked();
        let draft = format!("draft-{}", general().place_key());
        let send = match touch {
            true => "send".to_owned(),
            false => format!("{draft}/send"),
        };
        cx.simulate_input(&format!("{draft}/editor"), "on its way");
        cx.simulate_click(&send);
        cx.run_until_parked();
        let posted = talk.posted.borrow().iter().find_map(|op| match op {
            conversations::Op::Post { message_id, .. } => Some(message_id.clone()),
            _ => None,
        });
        let post = posted.expect("the words were posted");
        assert_eq!(rises(&cx, &post), Some(22.));
        assert_eq!(rises(&cx, "m3"), None);
        let delivered = MsgRow {
            message_id: post.clone(),
            ..row(4, 7, "on its way")
        };
        comes(&mut cx, &talk, delivered);
        assert!(cx.find(&format!("chat-message-{post}-row")).is_some());
        assert_eq!(rises(&cx, "m3"), None);
        comes(&mut cx, &talk, row(5, 8, "an answer"));
        assert_eq!(rises(&cx, &post), None);
        assert_eq!(rises(&cx, "m5"), Some(8.));
    }
}
