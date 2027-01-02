//! A new post rises into its place once, the reader's own from the composer and another's a little,
//! and what already stood in the list stands.
use super::threads::{list_hangs_at_its_foot, list_shows};
use super::writing::{opened_at, post_at};
use super::*;
use conversations::frame::Given;
use view::methods::{FrameLayout, Framing, FramingGiven};

pub(super) fn general() -> Address {
    Address::of(chat::room("general"))
}

pub(super) fn rises(cx: &TestAppContext, post: &str) -> Option<f32> {
    let row = cx.interactivity(&format!("chat-message-{post}-row"));
    let motion = row.motion.as_ref()?;
    assert!(motion.repeat.is_none(), "{post} comes to rest");
    let [_, below] = motion.enter.as_ref()?.pose.translate?;
    Some(below)
}

pub(super) fn draft_key(at: &Address) -> String {
    let target = crate::composer::Target::Post {
        channel: at.place_key(),
        thread: None,
    };
    target.key()
}

fn sends_a_picture_alone(cx: &mut TestAppContext, view: &Entity<Conversation>, at: &Address) {
    cx.update(view, |chat, _, cx| {
        let mut draft = chat.drafts.entry(&draft_key(at), cx);
        draft.attach(
            view::methods::Picked {
                file: 12,
                name: "cover.png".into(),
                size: 5,
            },
            None,
        );
        cx.notify();
    });
    post_at(cx, view, &at.place_key(), None, "");
}

fn waiting_names(view: &Entity<Conversation>, at: &Address) -> Vec<String> {
    let rows = view.read(|chat| chat.waiting_rows(&at.place_key()));
    rows.into_iter().map(|row| row.message_id).collect()
}

pub(super) fn comes(cx: &mut TestAppContext, talk: &Talk, post: MsgRow) {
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
        list_hangs_at_its_foot(&mut cx, "chat-timeline");
        assert_eq!(rises(&cx, "m4"), Some(8.), "it is at the foot");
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

pub(super) fn filling_its_screen(touch: bool) -> (TestAppContext, Entity<Conversation>, Talk) {
    let (mut cx, view, talk) = opened_at(&general());
    cx.simulate_touch(touch);
    cx.host().stream::<FramingGiven>().send(Framing {
        layout: FrameLayout::Fill,
        given: borsh::to_vec(&Given::default()).unwrap(),
        hears: false,
    });
    cx.run_until_parked();
    (cx, view, talk)
}

pub(super) fn field_and_send(touch: bool) -> (String, String) {
    let draft = format!("draft-{}", general().place_key());
    let send = match touch {
        true => "send".to_owned(),
        false => format!("{draft}/send"),
    };
    (format!("{draft}/editor"), send)
}

#[test]
fn the_readers_own_post_rises_from_the_composer_and_keeps_its_row_once_delivered() {
    for touch in [false, true] {
        let (mut cx, _view, talk) = filling_its_screen(touch);
        let (field, send) = field_and_send(touch);
        cx.simulate_input(&field, "on its way");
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

#[test]
fn the_readers_own_post_stands_in_the_frame_its_words_leave_the_field() {
    for touch in [false, true] {
        let (mut cx, view, _talk) = filling_its_screen(touch);
        let (field, send) = field_and_send(touch);
        for words in ["two lines\nof it", "and one more"] {
            cx.simulate_input(&field, words);
            cx.run_until_parked();
            cx.host().never::<view::methods::HostRandom>();
            cx.simulate_click(&send);
            let left_in_the_field = view.read(|chat| {
                let draft = chat.drafts.get(&draft_key(&general())).unwrap();
                draft.field.text().to_owned()
            });
            assert_eq!(left_in_the_field, "", "touch {touch}");
            let sent = waiting_names(&view, &general());
            let sent = sent.last().expect("it waits to land");
            assert_eq!(rises(&cx, sent), Some(22.), "touch {touch}, {words}");
            cx.host().mints(words.len() as u64);
            cx.run_until_parked();
        }
    }
}

#[test]
fn a_picture_sent_alone_rises_once_and_has_one_name_until_it_is_delivered() {
    let at = general();
    let (mut cx, view, talk) = opened_at(&at);
    cx.host().never::<Ask<files::Files>>();
    cx.host().never::<Ask<files_trait::Asked>>();
    sends_a_picture_alone(&mut cx, &view, &at);
    let named = waiting_id(&view);
    assert_eq!(rises(&cx, &named), Some(22.));
    assert_eq!(
        waiting_names(&view, &at),
        [named.as_str()],
        "still going up"
    );
    let key = draft_key(&at);
    cx.update(&view, |chat, _, cx| {
        let mut draft = chat.drafts.get_mut(&key).unwrap();
        let post = &mut draft.waiting[0];
        let landed = conversations::message::Attachment {
            path: format!("/chat/general/{named}/cover.png"),
            snapshot: [8; 32],
            name: "cover.png".into(),
            size: 5,
            content_type: "image/png".into(),
        };
        post.files[0].open = Some(crate::composer::Upload::Landed(landed));
        let target = post.target.clone();
        drop(draft);
        chat.advance(&target, cx);
    });
    cx.run_until_parked();
    let posted = talk.posted.borrow().iter().any(|op| match op {
        conversations::Op::Post { message_id, .. } => *message_id == named,
        _ => false,
    });
    assert!(posted, "the picture was posted");
    assert_eq!(waiting_names(&view, &at), [named.as_str()]);
    let delivered = MsgRow {
        message_id: named.clone(),
        ..row(4, 7, "cover")
    };
    comes(&mut cx, &talk, delivered);
    comes(&mut cx, &talk, row(5, 8, "an answer"));
    assert_eq!(rises(&cx, &named), None);
    assert_eq!(rises(&cx, "m5"), Some(8.));
}

#[test]
fn a_picture_sent_before_its_places_seal_is_read_has_its_name_already() {
    let talk = Talk::new();
    talk.seal_unread.set(true);
    let (mut cx, view, _talk) = open_on(talk, |_| {});
    sends_a_picture_alone(&mut cx, &view, &at());
    assert_eq!(waiting_names(&view, &at()), [waiting_id(&view)]);
}

#[test]
fn a_post_refused_an_id_takes_one_where_it_stands_when_it_is_sent_again() {
    let at = general();
    let (mut cx, view, _talk) = opened_at(&at);
    cx.host()
        .refuse::<view::methods::HostRandom>("failed", "No ID");
    post_at(&mut cx, &view, &at.place_key(), None, "on its way");
    let unnamed = format!("{}/waiting/1", draft_key(&at));
    assert_eq!(rises(&cx, &unnamed), Some(22.));
    cx.host().mints(0);
    cx.simulate_click(&format!("delivery-{unnamed}-retry"));
    cx.run_until_parked();
    let given = waiting_id(&view);
    assert_eq!(waiting_names(&view, &at), [given.as_str()]);
    assert_eq!(rises(&cx, &given), None, "it stood there already");
}

/// Its list is there from the first, so the line goes on in it and nothing takes its place.
#[test]
fn the_first_message_of_a_room_comes_under_its_opening_line_in_the_list_that_held_it() {
    let opening = "Alone with a new agent";
    for touch in [false, true] {
        let talk = Talk::new();
        talk.rows.borrow_mut().clear();
        talk.replies.borrow_mut().clear();
        let (mut cx, view, talk) = open_on(talk, |cx| cx.simulate_touch(touch));
        cx.update(&view, |chat, _, cx| {
            chat.intro = Some(opening.into());
            cx.notify();
        });
        cx.run_until_parked();
        let rows = |cx: &TestAppContext| match cx.find("chat-timeline").and_then(list_in) {
            Some(view::wire::Node::List { item_count, .. }) => *item_count,
            _ => 0,
        };
        assert_eq!(rows(&cx), 1, "touch: {touch}, {:?}", cx.texts());
        assert!(cx.has_text(opening), "touch: {touch}, {:?}", cx.texts());
        talk.rows.borrow_mut().push(row(1, 8, "good morning"));
        moved(&mut cx);
        assert!(rows(&cx) > 1, "touch: {touch}");
        assert!(cx.has_text(opening) & cx.has_text("good morning"));
    }
}
