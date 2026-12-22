//! The inbox against a fake host: conversations' `Saved` answered here, each saved message a row
//! that opens its room, and one taken out of Saved showing Undo in its place.
use crate::ChannelInfo;
use chat::{PostPolicy, Principal};
use conversations::{MsgRow, Op, Query, Reply};
use view::methods::Query as Ask;
use view::methods::{HostId, HostSession, Session, Submit};
use view::testing::TestAppContext;
use view::{Entity, Theme};

use super::*;

fn page<T>(items: Vec<T>) -> chat::PageResponse<T> {
    chat::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn channel(id: &str, name: &str, head_seq: u64) -> ChannelInfo {
    ChannelInfo {
        channel: chat::ChannelRow {
            id: id.into(),
            name: name.into(),
            created_at: 0,
            post_policy: PostPolicy::Open,
            owner: Principal::Account(7),
            archived: false,
        },
        head_seq: Some(head_seq),
        meta: Default::default(),
        seated: true,
    }
}

fn row(seq: u64, author: u64) -> MsgRow {
    MsgRow {
        root_key: chat::room("general").key(),
        seq,
        message_id: format!("m{seq}"),
        height: 1,
        ..MsgRow::by(Principal::Account(author))
    }
}

fn desk_with(saved: Vec<conversations::SavedMessage>) -> (TestAppContext, Entity<Inbox>) {
    let mut cx = TestAppContext::new();
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    cx.host()
        .handle::<Submit<conversations::Conversations>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host()
        .handle::<Ask<conversations::Conversations>>(move |query| {
            Ok(match query {
                Query::Saved { .. } => Reply::Saved(page(saved.clone())),
                Query::Quotes { sources, .. } => Reply::Quoted(page(
                    (sources.into_iter())
                        .map(|(resource, seq)| {
                            let held = saved.iter().find(|kept| kept.message.seq == seq);
                            let edited = held.map(|kept| {
                                let blocks = conversations::parse_message("Edited since");
                                MsgRow {
                                    text: conversations::plain_text(&blocks),
                                    blocks,
                                    ..kept.message.clone()
                                }
                            });
                            ((resource, seq), edited)
                        })
                        .collect(),
                )),
                query => panic!("unexpected conversations query: {query:?}"),
            })
        });
    let view = cx.open::<Inbox>();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(7),
        connected: true,
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    let names = conversations::view::Names::from_roster(
        [(7, "eddy"), (8, "reviewer"), (9, "ada")].map(|(number, name)| chat::Profile {
            number,
            name: name.into(),
            kind: chat::Kind::User,
        }),
    );
    let rooms = [channel("general", "General", 9)];
    cx.update(&view, |desk, _, cx| {
        desk.take_from_chat(
            &rooms.iter().collect::<Vec<_>>(),
            Some(&names),
            Faces::default(),
            &Default::default(),
            cx,
        )
    });
    cx.run_until_parked();
    (cx, view)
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
        saved_message(5, 9, "The runbook is ops/disk.md", 2_000),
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
    let mut elsewhere = saved_message(4, 9, "A note on a page", 3_000);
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
    let mut saved = saved_message(5, 9, "<@8> the runbook is ops/disk.md", 2_000);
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
fn a_block_that_edits_a_saved_message_reads_that_message_alone() {
    let (mut cx, _view) = desk_with(two_saved());
    let lists = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Ask<conversations::Conversations>>();
        let list = |query: &&Query| matches!(query, Query::Saved { .. });
        asked.iter().filter(list).count()
    };
    let listed = lists(&cx);
    let root_key = two_saved()[0].message.root_key.clone();
    let edited = conversations::tables::MESSAGES.key(&(root_key, 5u64));
    let changes = cx
        .host()
        .stream::<view::methods::Changes<conversations::Conversations>>();
    changes.send(Some(view::methods::Change {
        height: 9,
        keys: vec![edited],
    }));
    cx.run_until_parked();
    assert_eq!(lists(&cx), listed, "the list is not read again");
    let asked = cx.host().requests::<Ask<conversations::Conversations>>();
    let quoted = |query: &Query| match query {
        Query::Quotes { sources, .. } => sources.iter().map(|(_, seq)| *seq).eq([5]),
        _ => false,
    };
    assert!(asked.iter().any(quoted), "{asked:?}");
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
