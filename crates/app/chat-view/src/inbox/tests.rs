//! The Inbox as a person opens it in chat, against a fake host: conversations' `Saved` answered here,
//! each saved message a row that opens its room, and one taken out of Saved showing Undo in its place.
use std::cell::RefCell;
use std::rc::Rc;

use chat::{Principal, Query};
use conversations::{MsgRow, Op};
use view::Theme;
use view::methods::{
    ClipboardWrite, HostNavigate, HostReturn, HostSession, KeyState, Navigation, Session, Submit,
    WatchKey,
};
use view::testing::TestAppContext;

use super::*;
use crate::Page;
use crate::tests::{
    Answer, Asked, answer_both, channel, chat_reply, configure, page, seat, session,
};

fn row(seq: u64, author: u64) -> MsgRow {
    MsgRow {
        root_key: chat::room("general").key(),
        seq,
        message_id: format!("m{seq}"),
        height: 1,
        ..MsgRow::by(Principal::Account(author))
    }
}

type Kept = Rc<RefCell<Vec<conversations::SavedMessage>>>;

fn desk_with(saved: Vec<conversations::SavedMessage>) -> (TestAppContext, Entity<Inbox>) {
    desk_keeping(Kept::new(saved.into()), Rc::new(RefCell::new("General")))
}

fn chat_keeping(
    saved: Kept,
    general: Rc<RefCell<&'static str>>,
    touch: bool,
) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Talk(conversations::Query::Saved { account: 7, .. }) => {
                let saved = saved.borrow().clone();
                Answer::Talk(conversations::Reply::Saved(page(saved)))
            }
            Asked::Chat(Query::Rooms { .. }) => {
                Answer::Rooms(page(vec![channel("general", *general.borrow(), 3)]))
            }
            query => chat_reply(query),
        })
    });
    let view = cx.open::<Chat>();
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    seat(&mut cx);
    (cx, view)
}

fn desk_keeping(
    saved: Kept,
    general: Rc<RefCell<&'static str>>,
) -> (TestAppContext, Entity<Inbox>) {
    let (mut cx, view) = chat_keeping(saved, general, false);
    cx.simulate_click("chat-sidebar-inbox");
    cx.run_until_parked();
    let inbox = view.read(|chat| chat.inbox.clone());
    (cx, inbox.expect("a seated reader has an Inbox"))
}

fn export(cx: &mut TestAppContext, name: &str) {
    let Some(out) = view::testing::screens("DESK_SCREEN_EXPORT", "desk/fixtures") else {
        return;
    };
    let (width, height) = match (name.contains("phone"), name.contains("narrow")) {
        (true, _) => (390., 844.),
        (false, true) => (440., 760.),
        (false, false) => (1100., 760.),
    };
    cx.simulate_resize(width, height);
    for (theme, look) in [(Theme::dark(), "dark"), (Theme::light(), "light")] {
        cx.set_global(theme);
        cx.run_until_parked();
        std::fs::write(
            out.join(format!("{name}-{look}.json")),
            serde_json::to_vec(&cx.whole_frame()).unwrap(),
        )
        .unwrap();
    }
}

fn saved_message(seq: u64, author: u64, text: &str, saved_at: u64) -> conversations::SavedMessage {
    let blocks = conversations::parse_message(text);
    conversations::SavedMessage {
        saved_at,
        message: MsgRow {
            text: conversations::plain_text(&blocks),
            blocks,
            ..row(seq, author)
        },
    }
}

fn two_saved() -> Vec<conversations::SavedMessage> {
    vec![
        saved_message(5, 10, "The runbook is ops/disk.md", 2_000),
        saved_message(2, 8, "Inbox is live", 1_000),
    ]
}

fn saves(cx: &TestAppContext) -> Vec<(u64, bool)> {
    let sent = cx.host().requests::<Submit<conversations::Conversations>>();
    (sent.into_iter())
        .filter_map(|op| match op {
            Op::Save { seq, saved, .. } => Some((seq, saved)),
            _ => None,
        })
        .collect()
}

fn shown(desk: &Inbox) -> Vec<(u64, bool)> {
    (desk.saved_shown().iter())
        .map(|shown| match shown {
            crate::inbox::saved::Shown::Kept(saved) => (saved.message.seq, true),
            crate::inbox::saved::Shown::Removed(saved) => (saved.message.seq, false),
        })
        .collect()
}

#[test]
fn the_inbox_lists_saved_messages_newest_saved_first() {
    let (mut cx, view) = desk_with(two_saved());
    assert!(
        cx.has_text("The runbook is ops/disk.md"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Inbox is live"));
    assert!(cx.has_text("#General"));
    view.read(|desk| assert_eq!(shown(desk), [(5, true), (2, true)]));
    export(&mut cx, "desk-saved-desktop");
}

#[test]
fn a_saved_message_outside_a_chat_room_is_not_listed() {
    let mut elsewhere = saved_message(4, 10, "A note on a page", 3_000);
    elsewhere.message.root_key = "ducktape-industries/pages page 1".into();
    let mut saved = two_saved();
    saved.push(elsewhere);
    let (cx, view) = desk_with(saved);
    assert!(!cx.has_text("A note on a page"), "{:?}", cx.texts());
    view.read(|desk| assert_eq!(shown(desk), [(5, true), (2, true)]));
}

#[test]
fn a_message_taken_out_of_saved_shows_undo_which_saves_it_again() {
    let (mut cx, view) = desk_with(two_saved());
    cx.simulate_click("desk-saved-general-5-unsave");
    cx.run_until_parked();
    assert_eq!(saves(&cx), [(5, false)]);
    assert!(cx.has_text("Removed from Saved"), "{:?}", cx.texts());
    view.read(|desk| assert_eq!(shown(desk), [(5, false), (2, true)]));
    export(&mut cx, "desk-saved-removed-desktop");
    cx.simulate_click("desk-saved-general-5-removed-undo");
    cx.run_until_parked();
    assert_eq!(saves(&cx), [(5, false), (5, true)]);
    assert!(!cx.has_text("Removed from Saved"));
}

#[test]
fn a_saved_messages_copied_link_is_told_in_a_line_that_goes_by_itself() {
    let (mut cx, _view) = desk_with(two_saved());
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    let pressed = view::MouseDownEvent {
        button: view::MouseButton::Right,
        position: view::Point {
            x: view::px(240.),
            y: view::px(180.),
        },
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    };
    cx.simulate_mouse_down("desk-saved-general-5", pressed);
    cx.run_until_parked();
    cx.simulate_click("desk-saved-menu/copy-link");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ClipboardWrite>().len(), 1);
    assert_eq!(cx.answers(), [(1, crate::inbox::words::LINK_COPIED.said())]);
}

#[test]
fn a_saved_messages_refused_link_says_the_copy_failed_and_a_copy_that_works_takes_it_down() {
    let (mut cx, view) = desk_with(two_saved());
    let copy = |cx: &mut TestAppContext| {
        cx.update(&view, |desk, _, cx| desk.copy_saved_link("general", 5, cx));
        cx.run_until_parked();
    };
    let why = "The clipboard is locked.";
    cx.host().refuse::<ClipboardWrite>("host_fault", why);
    copy(&mut cx);
    assert!(cx.lies_over_content("desk-saved-refused"));
    assert!(cx.has_text(why), "{:?}", cx.texts());
    assert!(cx.answers().is_empty());
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    copy(&mut cx);
    assert!(cx.find("desk-saved-refused").is_none(), "{:?}", cx.texts());
    assert_eq!(cx.answers(), [(1, crate::inbox::words::LINK_COPIED.said())]);
}

#[test]
fn nothing_saved_says_so() {
    let (mut cx, _view) = desk_with(Vec::new());
    assert!(cx.has_text("Nothing saved"), "{:?}", cx.texts());
    export(&mut cx, "desk-saved-empty-desktop");
}

#[test]
fn a_phone_shows_the_saved_messages() {
    let (mut cx, _view) = desk_with(two_saved());
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(cx.has_text("Inbox is live"), "{:?}", cx.texts());
    export(&mut cx, "desk-saved-phone");
}

#[test]
fn a_saved_row_names_its_mentions_and_finds_a_file_in_a_fold() {
    let file = conversations::message::Attachment {
        path: "/shared/notes.txt".into(),
        snapshot: [0; 32],
        name: "notes.txt".into(),
        size: 3,
        content_type: "text/plain".into(),
    };
    let mut saved = saved_message(5, 10, "<@8> the runbook is ops/disk.md", 2_000);
    saved.message.blocks.push(conversations::Block::Details {
        summary: Vec::new(),
        blocks: vec![conversations::Block::Attachment(file)],
    });
    let (cx, _view) = desk_with(vec![saved]);
    assert!(
        cx.has_text("@reviewer the runbook is ops/disk.md"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("notes.txt"), "{:?}", cx.texts());
}

#[test]
fn a_saved_message_edited_is_shown_as_it_reads_now() {
    let kept = Kept::new(two_saved().into());
    let (mut cx, _view) = desk_keeping(kept.clone(), Rc::new(RefCell::new("General")));
    assert!(
        cx.has_text("The runbook is ops/disk.md"),
        "{:?}",
        cx.texts()
    );
    kept.borrow_mut()[0] = saved_message(5, 10, "Edited since", 2_000);
    cx.host().stand::<conversations::Conversations>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("Edited since"), "{:?}", cx.texts());
    assert!(!cx.has_text("The runbook is ops/disk.md"));
}

#[test]
fn a_room_renamed_reads_by_its_new_name_in_the_open_inbox() {
    let general = Rc::new(RefCell::new("General"));
    let (mut cx, _view) = desk_keeping(Kept::new(two_saved().into()), general.clone());
    assert!(cx.has_text("#General"), "{:?}", cx.texts());
    *general.borrow_mut() = "Lobby";
    cx.host().stand::<chat::Chat>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("#Lobby"), "{:?}", cx.texts());
    assert!(!cx.has_text("#General"));
}

#[test]
fn a_save_refused_after_the_reader_changed_says_nothing_to_the_next_one() {
    let (mut cx, _view) = desk_with(two_saved());
    let refused = |cx: &TestAppContext| {
        let texts = cx.texts();
        texts.iter().any(|text| text.contains("Saved is closed"))
    };
    cx.host().never::<Submit<conversations::Conversations>>();
    cx.simulate_click("desk-saved-general-5-unsave");
    cx.run_until_parked();
    cx.host().stream::<HostSession>().send(Session {
        signer: "0a0b".into(),
        account: Some(10),
        ..session()
    });
    cx.run_until_parked();
    cx.host()
        .refuse::<Submit<conversations::Conversations>>("refused", "Saved is closed");
    cx.host()
        .answer_held::<Submit<conversations::Conversations>>();
    cx.run_until_parked();
    assert!(!refused(&cx), "{:?}", cx.texts());
    assert!(cx.has_text("Nothing saved"), "{:?}", cx.texts());
}

#[test]
fn a_refused_unsave_says_why_over_the_list_until_it_is_read_or_put_away() {
    for (touch, is_read) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut cx, _view) = desk_with(two_saved());
        cx.simulate_touch(touch);
        cx.host()
            .refuse::<Submit<conversations::Conversations>>("refused", "Saved is closed");
        cx.simulate_click("desk-saved-general-5-unsave");
        cx.run_until_parked();
        assert!(cx.lies_over_content("desk-saved-refused"));
        match is_read {
            true => cx.simulate_seconds(15),
            false => cx.simulate_click("desk-saved-refused-dismiss"),
        }
        cx.run_until_parked();
        let is_said = cx.find("desk-saved-refused").is_some();
        assert!(!is_said, "{:?}", cx.texts());
    }
}

#[test]
fn a_head_that_moves_no_saved_age_draws_nothing() {
    let (mut cx, _) = desk_with(two_saved());
    let head = |cx: &mut TestAppContext, time: u64| {
        cx.host()
            .stream::<view::methods::ChainHeads>()
            .send(view::methods::Head {
                time,
                ..view::methods::Head::default()
            });
        cx.run_until_parked();
    };
    let late = 10 * 86_400_000 + 58_000;
    head(&mut cx, late);
    let renders = cx.renders();
    for second in 1..=4 {
        head(&mut cx, late + second * 1000);
    }
    assert_eq!(
        cx.renders(),
        renders,
        "a minute turned, and every row still reads Saved 10d ago"
    );
    head(&mut cx, late + 86_400_000);
    assert!(
        cx.renders() > renders,
        "a day on, every row reads Saved 11d ago"
    );
}

#[test]
fn a_saved_message_is_described_by_its_words_and_its_menu_opens_from_the_keys() {
    let (mut cx, _view) = desk_with(two_saved());
    let row = cx.interactivity("desk-saved-general-5");
    let label = row.aria.label.as_ref().expect("a name").to_string();
    let read = "ada in #General, Saved ";
    assert!(label.starts_with(read), "{label}");
    assert!(label.ends_with(" ago"), "{label}");
    let words = row.aria.description.as_deref();
    assert_eq!(words, Some("The runbook is ops/disk.md"));
    cx.simulate_focus(saved::SAVED_LIST);
    cx.simulate_key_down(saved::SAVED_LIST, "shift-f10");
    cx.run_until_parked();
    cx.simulate_bounds("desk-saved-menu-anchor", (20., 60.), (400., 72.));
    cx.run_until_parked();
    assert!(cx.find("desk-saved-menu/copy-link").is_some());
    let focused = cx.focused().and_then(|node| node.key());
    assert_eq!(focused, Some(saved::SAVED_MENU));
}

#[test]
fn an_inbox_nobody_reads_says_why() {
    let (mut cx, _view) = desk_with(two_saved());
    cx.host().stream::<WatchKey>().send(KeyState::Absent);
    cx.host().stream::<HostSession>().send(Session {
        account: None,
        ..session()
    });
    cx.run_until_parked();
    assert!(cx.find("desk-nobody").is_some(), "{:?}", cx.texts());
    assert!(cx.find("desk-saved-loading").is_none(), "it reads nothing");
}

fn last_step(cx: &TestAppContext) -> Option<Navigation> {
    cx.host().requests::<HostNavigate>().pop()
}

fn top(cx: &mut TestAppContext, view: &Entity<Chat>) -> Page {
    cx.update(view, |chat, _, cx| *chat.pages(cx).top())
}

fn inbox_visited(touch: bool) -> (TestAppContext, Entity<Chat>, Vec<u8>) {
    let general = Rc::new(RefCell::new("General"));
    let (mut cx, view) = chat_keeping(Kept::new(two_saved().into()), general, touch);
    cx.simulate_click(match touch {
        true => "chat-rooms-inbox",
        false => "chat-sidebar-inbox",
    });
    cx.run_until_parked();
    let Some(Navigation::Visit(inbox)) = last_step(&cx) else {
        panic!("the Inbox is a step from the rooms");
    };
    (cx, view, inbox)
}

#[test]
fn back_from_a_message_opened_in_the_inbox_shows_the_inbox_and_then_the_rooms() {
    for touch in [false, true] {
        let (mut cx, view, inbox) = inbox_visited(touch);
        cx.simulate_click("desk-saved-general-5");
        cx.run_until_parked();
        assert_eq!(top(&mut cx, &view), Page::Room);
        let Some(Navigation::Visit(room)) = last_step(&cx) else {
            panic!("the message is a step from the Inbox");
        };
        if touch {
            assert_eq!(cx.back_handler(), None, "Back there is the window's");
            cx.simulate_click("chat-room-page-back");
            cx.run_until_parked();
            assert_eq!(last_step(&cx), Some(Navigation::Back));
        }
        let rooms = Vec::new();
        for (place, leads_to) in [
            (&inbox, Page::Inbox),
            (&room, Page::Room),
            (&inbox, Page::Inbox),
            (&rooms, Page::Rooms),
            (&inbox, Page::Inbox),
        ] {
            cx.host().stream::<HostReturn>().send(place.clone());
            cx.run_until_parked();
            assert_eq!(top(&mut cx, &view), leads_to);
            let is_listed = cx.find("desk-saved-general-5").is_some();
            assert_eq!(is_listed, leads_to == Page::Inbox);
            assert_eq!(last_step(&cx), Some(Navigation::Replace(place.clone())));
        }
    }
}

#[test]
fn an_inbox_closed_by_its_own_back_leaves_its_visit_to_the_rooms() {
    for (touch, swiped) in [(false, false), (true, false), (true, true)] {
        let (mut cx, view, _inbox) = inbox_visited(touch);
        match swiped {
            true => cx.simulate_back(),
            false => cx.simulate_click("desk-saved-back"),
        }
        cx.run_until_parked();
        assert_eq!(top(&mut cx, &view), Page::Rooms);
        assert_eq!(last_step(&cx), Some(Navigation::Replace(Vec::new())));
    }
}
