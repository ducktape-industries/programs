//! What the reader saved, as they read it on the page its link opens: in a pane, on a phone and in a
//! frame whose embedder draws the head.
use super::*;
use conversations::{Op, SavedMessage};
use view::methods::{ClipboardWrite, KeyState, LinkVisit, WatchKey};

fn saved_message(seq: u64, author: u64, text: &str, saved_at: u64) -> SavedMessage {
    let blocks = conversations::parse_message(text);
    SavedMessage {
        saved_at,
        message: MsgRow {
            text: conversations::plain_text(&blocks),
            blocks,
            ..row(seq, author, "")
        },
    }
}

fn two_saved() -> Vec<SavedMessage> {
    vec![
        saved_message(5, 8, "The runbook is ops/disk.md", 2_000),
        saved_message(2, 7, "Inbox is live", 1_000),
    ]
}

fn opens(saved: Vec<SavedMessage>, touch: bool) -> (TestAppContext, Entity<Conversation>, Talk) {
    let (mut cx, view, talk) = opened();
    *talk.every_saved.borrow_mut() = saved;
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    cx.host().stream::<HostRoute>().send("saved".into());
    cx.run_until_parked();
    (cx, view, talk)
}

fn shown(view: &Entity<Conversation>) -> Vec<(u64, bool)> {
    use crate::saved_page::Shown;
    view.read(|chat| {
        (chat.saved_page.shown().iter())
            .map(|row| match row {
                Shown::Kept(saved) => (saved.message.seq, true),
                Shown::Removed(saved) => (saved.message.seq, false),
            })
            .collect()
    })
}

fn saves(talk: &Talk) -> Vec<(u64, bool)> {
    (talk.posted.borrow().iter())
        .filter_map(|op| match op {
            Op::Save { seq, saved, .. } => Some((*seq, *saved)),
            _ => None,
        })
        .collect()
}

#[test]
fn it_takes_the_rooms_place_and_lists_what_was_saved_newest_first_wherever_it_was_said() {
    for touch in [false, true] {
        let (cx, view, _) = opens(two_saved(), touch);
        view.read(|chat| assert!(chat.room.is_none()));
        assert_eq!(shown(&view), [(5, true), (2, true)]);
        for said in ["The runbook is ops/disk.md", "Inbox is live"] {
            assert!(cx.has_text(said), "touch {touch}: {:?}", cx.texts());
        }
        assert!(cx.has_text("Block of page 7"), "{:?}", cx.texts());
        assert!(cx.has_text("Saved messages"), "a pane has no other head");
    }
}

#[test]
fn an_embedder_that_draws_the_head_itself_gets_the_list_alone() {
    let (mut cx, ..) = opens(two_saved(), false);
    let given = view::Given {
        titled: true,
        ..view::Given::default()
    };
    cx.host().stream::<FramingGiven>().send(Framing {
        given: given.to_bytes(),
        ..Framing::default()
    });
    cx.run_until_parked();
    assert!(!cx.has_text("Saved messages"), "{:?}", cx.texts());
    assert!(cx.has_text("Inbox is live"), "{:?}", cx.texts());
}

#[test]
fn a_rooms_route_puts_it_away_and_a_saved_message_opens_where_it_stands() {
    let (mut cx, view, _) = opens(two_saved(), false);
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    cx.simulate_click("saved-m5");
    cx.run_until_parked();
    let link = crate::links::message_link(&session().chain_id, &place(), 5);
    let opened: Vec<_> = (cx.host().requests::<LinkVisit>().into_iter())
        .map(|visit| visit.link)
        .collect();
    assert_eq!(opened, Vec::from_iter(link));
    cx.host().stream::<HostRoute>().send(route());
    cx.run_until_parked();
    view.read(|chat| assert!(!chat.saved_page.opened));
    assert!(cx.has_text("a third"), "{:?}", cx.texts());
}

#[test]
fn a_message_taken_out_shows_undo_which_saves_it_again() {
    let (mut cx, view, talk) = opens(two_saved(), false);
    cx.simulate_click("saved-m5-unsave");
    cx.run_until_parked();
    assert_eq!(saves(&talk), [(5, false)]);
    assert!(cx.has_text("Removed from Saved"), "{:?}", cx.texts());
    assert_eq!(shown(&view), [(5, false), (2, true)]);
    cx.simulate_click("saved-m5-removed-undo");
    cx.run_until_parked();
    assert_eq!(saves(&talk), [(5, false), (5, true)]);
    assert!(!cx.has_text("Removed from Saved"));
}

#[test]
fn a_copied_link_is_told_in_a_line_that_goes_by_itself() {
    let (mut cx, ..) = opens(two_saved(), false);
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
    cx.simulate_mouse_down("saved-m5", pressed);
    cx.run_until_parked();
    cx.simulate_click("saved-menu/copy-link");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ClipboardWrite>().len(), 1);
    assert_eq!(cx.answers(), [(1, words::LINK_COPIED.said())]);
}

#[test]
fn a_refused_copy_says_why_until_a_copy_that_works_takes_it_down() {
    let (mut cx, view, _) = opens(two_saved(), false);
    let copy = |cx: &mut TestAppContext| {
        cx.update(&view, |chat, _, cx| chat.copy_saved_link("m5", cx));
        cx.run_until_parked();
    };
    let why = "The clipboard is locked.";
    cx.host().refuse::<ClipboardWrite>("host_fault", why);
    copy(&mut cx);
    assert!(cx.lies_over_content("saved-refused"));
    assert!(cx.has_text(why), "{:?}", cx.texts());
    assert!(cx.answers().is_empty());
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    copy(&mut cx);
    assert!(cx.find("saved-refused").is_none(), "{:?}", cx.texts());
    assert_eq!(cx.answers(), [(1, words::LINK_COPIED.said())]);
}

#[test]
fn nothing_saved_says_so() {
    let (cx, ..) = opens(Vec::new(), false);
    assert!(cx.has_text("Nothing saved"), "{:?}", cx.texts());
}

#[test]
fn a_row_names_its_mentions_and_finds_a_file_in_a_fold() {
    let file = conversations::message::Attachment {
        path: "/shared/notes.txt".into(),
        snapshot: [0; 32],
        name: "notes.txt".into(),
        size: 3,
        content_type: "text/plain".into(),
    };
    let mut saved = saved_message(5, 7, "<@8> the runbook is ops/disk.md", 2_000);
    saved.message.blocks.push(conversations::Block::Details {
        summary: Vec::new(),
        blocks: vec![conversations::Block::Attachment(file)],
    });
    let (cx, ..) = opens(vec![saved], false);
    let said = "@ada the runbook is ops/disk.md";
    assert!(cx.has_text(said), "{:?}", cx.texts());
    assert!(cx.has_text("notes.txt"), "{:?}", cx.texts());
}

#[test]
fn a_message_edited_and_a_place_renamed_read_as_they_are_now() {
    let (mut cx, _view, talk) = opens(two_saved(), false);
    talk.every_saved.borrow_mut()[0] = saved_message(5, 8, "Edited since", 2_000);
    let answering = talk.clone();
    cx.host()
        .handle::<Ask<::conversations::Conversations>>(move |query| {
            Ok(match query {
                conversations::Query::Label { resource } => {
                    conversations::Reply::Label(Some(conversations::Label {
                        title: "Renamed page".into(),
                        path: vec![resource.id],
                    }))
                }
                query => answering.answer(query),
            })
        });
    moved(&mut cx);
    assert!(cx.has_text("Edited since"), "{:?}", cx.texts());
    assert!(!cx.has_text("The runbook is ops/disk.md"));
    assert!(cx.has_text("Renamed page"), "{:?}", cx.texts());
}

#[test]
fn a_save_refused_after_the_reader_changed_says_nothing_to_the_next_one() {
    let (mut cx, ..) = opens(two_saved(), false);
    cx.host().never::<Submit<::conversations::Conversations>>();
    cx.simulate_click("saved-m5-unsave");
    cx.run_until_parked();
    cx.host().stream::<HostSession>().send(Session {
        signer: "0a0b".into(),
        account: Some(8),
        ..session()
    });
    cx.run_until_parked();
    cx.host()
        .refuse::<Submit<::conversations::Conversations>>("refused", "Saved is closed");
    cx.host()
        .answer_held::<Submit<::conversations::Conversations>>();
    cx.run_until_parked();
    let texts = cx.texts();
    assert!(
        !texts.iter().any(|text| text.contains("Saved is closed")),
        "{texts:?}"
    );
    assert!(cx.has_text("Nothing saved"), "{texts:?}");
}

#[test]
fn a_refused_unsave_says_why_over_the_list_until_it_is_read_or_put_away() {
    for (touch, is_read) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut cx, view, _) = opens(two_saved(), touch);
        cx.host()
            .refuse::<Submit<::conversations::Conversations>>("refused", "Saved is closed");
        cx.simulate_click("saved-m5-unsave");
        cx.run_until_parked();
        assert!(cx.lies_over_content("saved-refused"));
        assert_eq!(shown(&view), [(5, true), (2, true)], "it is still saved");
        match is_read {
            true => cx.simulate_seconds(15),
            false => cx.simulate_click("saved-refused-dismiss"),
        }
        cx.run_until_parked();
        assert!(cx.find("saved-refused").is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn a_row_is_described_by_its_words_and_its_menu_opens_from_the_keys() {
    let (mut cx, ..) = opens(two_saved(), false);
    let row = cx.interactivity("saved-m5");
    let label = row.aria.label.as_ref().expect("a name").to_string();
    let read = "ada in Block of page 7, Saved ";
    assert!(label.starts_with(read), "{label}");
    assert!(label.ends_with(" ago"), "{label}");
    let words = row.aria.description.as_deref();
    assert_eq!(words, Some("The runbook is ops/disk.md"));
    let list = crate::saved_page::LIST;
    cx.simulate_focus(list);
    cx.simulate_key_down(list, "shift-f10");
    cx.run_until_parked();
    cx.simulate_bounds("saved-menu-anchor", (20., 60.), (400., 72.));
    cx.run_until_parked();
    assert!(cx.find("saved-menu/copy-link").is_some());
    let focused = cx.focused().and_then(|node| node.key());
    assert_eq!(focused, Some(crate::saved_page::MENU));
}

#[test]
fn a_page_nobody_reads_says_why() {
    let (mut cx, ..) = opens(two_saved(), false);
    cx.host().stream::<WatchKey>().send(KeyState::Absent);
    cx.host().stream::<HostSession>().send(Session {
        account: None,
        ..session()
    });
    cx.run_until_parked();
    assert!(cx.find("saved-nobody").is_some(), "{:?}", cx.texts());
    assert!(cx.find("saved-loading").is_none(), "it reads nothing");
}
