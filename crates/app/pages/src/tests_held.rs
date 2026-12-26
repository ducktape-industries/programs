//! pages' hand-over of its comment notes to conversations: each note as a message under its block
//! in order, a page at a time from where the last handed one ended, and nothing left after it.
use ::program::{Env, MockHost, Origin, Principal, Program, QueryCtx};
use conversations::{Block as Said, Mark, Moved, Span};

use crate::state::{FOLLOWERS, NOTES, ON_BLOCK, THREADS};
use crate::*;

const ADA: u64 = 1;
const BO: u64 = 2;
const PAGE: PageId = 7;

fn conversations_env() -> Env {
    Env {
        origin: Origin::Program(conversations::PROGRAM.into()),
        ..MockHost::env(PROGRAM)
    }
}

fn ask(host: &MockHost, query: Query) -> Result<Reply, ::program::Error> {
    let ctx: QueryCtx = host.query(conversations_env());
    Pages::query(&ctx, query)
}

fn note(n: u64, by: u64, text: &str, marks: Vec<Marked>, time: Option<u64>) -> Note {
    Note {
        n,
        by,
        height: 10 + n,
        time,
        text: text.into(),
        marks,
    }
}

fn thread(host: &MockHost, thread: u64, block: BlockId, notes: Vec<Note>) {
    let ctx = host.exec(MockHost::env(PROGRAM));
    let row = Thread {
        thread,
        block,
        by: ADA,
        height: 10,
        notes: notes.len() as u64,
    };
    THREADS.put(&ctx, &(PAGE, !thread), &row);
    ON_BLOCK.insert(&ctx, &(PAGE, block, !thread));
    for note in notes {
        NOTES.put(&ctx, &(PAGE, thread, note.n), &note);
    }
}

fn registered(host: &MockHost) -> Vec<bool> {
    let to = ::program::ProgramId::from(conversations::PROGRAM);
    (host.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == to)
        .filter_map(|emitted| match abi::decode(&emitted.message.payload) {
            Ok(conversations::Op::Register { hooks }) => Some(hooks.hand.is_some()),
            _ => None,
        })
        .collect()
}

#[test]
fn pages_registers_where_it_goes_live_and_hands_only_while_it_holds_notes() {
    let fresh = MockHost::default();
    Pages::init(&fresh.exec(MockHost::env(PROGRAM)), &[]).unwrap();
    assert_eq!(registered(&fresh), vec![false]);
    let host = seeded();
    host.take_emitted();
    let signed = MockHost::env(PROGRAM).signed([ADA as u8; 32], Some(ADA));
    let before = ::program::BlobId::Sha256([0; 32]);
    Pages::upgraded(::program::Upgrade::new(
        host.exec(MockHost::env(PROGRAM)),
        before,
    ))
    .unwrap();
    assert_eq!(registered(&host), vec![true]);
    let made = Op::CreatePage {
        page: PAGE + 1,
        place: Place::Shared,
        parent: None,
        title: "More".into(),
    };
    Pages::execute(&host.exec(signed.clone()), made).unwrap();
    let removed = Op::RemovePage { page: PAGE + 1 };
    Pages::execute(&host.exec(signed), removed).unwrap();
    assert_eq!(registered(&host), Vec::<bool>::new());
}

#[test]
fn a_page_is_heard_by_default_by_whoever_made_it_and_its_conversation_uses_no_threads() {
    let fresh = MockHost::default();
    Pages::init(&fresh.exec(MockHost::env(PROGRAM)), &[]).unwrap();
    let to = ::program::ProgramId::from(conversations::PROGRAM);
    let sent: Vec<conversations::Op> = (fresh.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == to)
        .filter_map(|emitted| abi::decode::<conversations::Op>(&emitted.message.payload).ok())
        .collect();
    let hearing_registered =
        (sent.iter()).any(|op| matches!(op, conversations::Op::RegisterHearing { .. }));
    let threads_off = sent.iter().any(|op| {
        matches!(
            op,
            conversations::Op::Switch {
                switch: conversations::Switch::Threads,
                on: false,
            }
        )
    });
    assert!(hearing_registered);
    assert!(threads_off);
    let host = seeded();
    let hearing = |id: String| match ask(
        &host,
        Query::Hearing {
            kind: "page".into(),
            id,
        },
    )
    .unwrap()
    {
        Reply::Hearing(hearing) => hearing,
        other => panic!("Hearing answers who hears a page, not {other:?}"),
    };
    let owned = conversations::Hearing {
        owner: Some(ADA),
        level: conversations::Level::All,
    };
    assert_eq!(hearing(PAGE.to_string()), Some(owned));
    assert_eq!(hearing("404".into()), None);
}

#[test]
fn a_page_link_names_its_page_and_nothing_else() {
    let fresh = MockHost::default();
    Pages::init(&fresh.exec(MockHost::env(PROGRAM)), &[]).unwrap();
    let to = ::program::ProgramId::from(conversations::PROGRAM);
    let link_registered = (fresh.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == to)
        .filter_map(|emitted| abi::decode::<conversations::Op>(&emitted.message.payload).ok())
        .any(|op| matches!(op, conversations::Op::Register { hooks } if hooks.link.is_some()));
    assert!(link_registered);
    let host = seeded();
    let link = |tail: &[&str]| match ask(
        &host,
        Query::Link {
            tail: tail.iter().map(|part| part.to_string()).collect(),
        },
    )
    .unwrap()
    {
        Reply::Link(named) => named,
        other => panic!("Link answers what a page link names, not {other:?}"),
    };
    let page = Some(conversations::Linked {
        kind: "page".to_owned(),
        id: PAGE.to_string(),
        seq: None,
    });
    assert_eq!(link(&[&PAGE.to_string()]), page);
    assert_eq!(link(&["seven"]), None);
    assert_eq!(link(&[&PAGE.to_string(), "run", "3"]), None);
    assert_eq!(link(&[]), None);
}

fn seeded() -> MockHost {
    let host = MockHost::default();
    let made = Op::CreatePage {
        page: PAGE,
        place: Place::Shared,
        parent: None,
        title: "Notes".into(),
    };
    let signed = MockHost::env(PROGRAM).signed([ADA as u8; 32], Some(ADA));
    Pages::execute(&host.exec(signed), made).unwrap();
    let mention = Marked {
        start: 3,
        end: 7,
        style: Style::Mention("<@2>".into()),
    };
    thread(
        &host,
        1,
        5,
        vec![
            note(0, ADA, "hi <@2>", vec![mention], Some(10_000)),
            note(1, BO, "yes", vec![], None),
        ],
    );
    thread(
        &host,
        2,
        5,
        vec![note(0, BO, "again", vec![], Some(12_000))],
    );
    thread(
        &host,
        3,
        6,
        vec![note(0, ADA, "other", vec![], Some(13_000))],
    );
    let ctx = host.exec(MockHost::env(PROGRAM));
    FOLLOWERS.insert(&ctx, &(PAGE, BO));
    host
}

fn held(host: &MockHost, limit: u32) -> conversations::Held {
    match ask(host, Query::Held { limit }).unwrap() {
        Reply::Held(held) => held,
        other => panic!("Held answers rows, not {other:?}"),
    }
}

fn handed(host: &MockHost, through: Vec<u8>) {
    Pages::execute(&host.exec(conversations_env()), Op::Handed { through }).unwrap();
}

fn messages(held: &conversations::Held) -> Vec<(String, u64, String, u64)> {
    held.rows
        .iter()
        .map(|row| match row {
            Moved::Message { row, .. } => (
                row.root_key.clone(),
                row.seq,
                row.message_id.clone(),
                row.time,
            ),
            other => panic!("pages hands messages alone, not {other:?}"),
        })
        .collect()
}

fn key_of(block: BlockId) -> String {
    discussed::block_address(PAGE, block).root_key()
}

#[test]
fn every_note_moves_as_a_message_under_its_block_numbered_through_its_page() {
    let host = seeded();
    let held = held(&host, 100);
    assert_eq!(
        messages(&held),
        vec![
            (key_of(5), 1, "pages-7-1-0".into(), 10_000),
            (key_of(5), 2, "pages-7-1-1".into(), 0),
            (key_of(5), 3, "pages-7-2-0".into(), 12_000),
            (key_of(6), 4, "pages-7-3-0".into(), 13_000),
        ]
    );
    let Moved::Message { row, .. } = &held.rows[0] else {
        panic!()
    };
    assert_eq!(row.author, Principal::Account(ADA));
    assert_eq!(
        row.blocks,
        vec![Said::Paragraph(vec![
            Span::plain("hi "),
            Span {
                text: "<@2>".into(),
                marks: vec![Mark::Mention(Principal::Account(BO))],
            },
        ])]
    );
}

#[test]
fn only_conversations_reads_the_notes_held() {
    let host = seeded();
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    assert!(Pages::query(&ctx, Query::Held { limit: 10 }).is_err());
}

#[test]
fn a_page_at_a_time_resumes_where_the_last_handed_one_ended() {
    let host = seeded();
    let first = held(&host, 2);
    assert_eq!(messages(&first).len(), 2);
    handed(&host, first.through.clone());
    let second = held(&host, 2);
    assert_eq!(
        messages(&second),
        vec![
            (key_of(5), 3, "pages-7-2-0".into(), 12_000),
            (key_of(6), 4, "pages-7-3-0".into(), 13_000),
        ]
    );
}

#[test]
fn a_page_moves_until_its_last_note_is_handed() {
    let host = seeded();
    let moving = |host: &MockHost| match ask(
        host,
        Query::Discussable {
            kind: "page".into(),
            id: PAGE.to_string(),
        },
    )
    .unwrap()
    {
        Reply::Discussable(Some(access)) => access.moving,
        other => panic!("a page is discussable, not {other:?}"),
    };
    assert!(moving(&host));
    loop {
        let page = held(&host, 3);
        if page.through.is_empty() {
            break;
        }
        handed(&host, page.through);
    }
    assert!(!moving(&host));
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    assert!(NOTES.scan(&ctx, NOTES.prefix_of(&PAGE)).unwrap().is_empty());
    assert!(
        THREADS
            .scan(&ctx, THREADS.prefix_of(&PAGE))
            .unwrap()
            .is_empty()
    );
    assert!(
        FOLLOWERS
            .scan(&ctx, FOLLOWERS.prefix_of(&PAGE))
            .unwrap()
            .is_empty()
    );
    handed(&host, Vec::new());
}

#[test]
fn a_page_conversations_has_not_taken_refuses_another_s_through() {
    let host = seeded();
    let first = held(&host, 2);
    handed(&host, first.through.clone());
    let again = Pages::execute(
        &host.exec(conversations_env()),
        Op::Handed {
            through: first.through,
        },
    );
    assert!(again.is_err());
}

#[test]
fn a_home_page_takes_posts_from_its_owner_alone() {
    let host = MockHost::default();
    let made = Op::CreatePage {
        page: PAGE,
        place: Place::Home(ADA),
        parent: None,
        title: "Mine".into(),
    };
    let signed = MockHost::env(PROGRAM).signed([ADA as u8; 32], Some(ADA));
    Pages::execute(&host.exec(signed), made).unwrap();
    let may = |who: u64| match ask(
        &host,
        Query::MayPost {
            kind: "page".into(),
            id: PAGE.to_string(),
            sender: Principal::Account(who),
        },
    )
    .unwrap()
    {
        Reply::MayPost(may) => may,
        other => panic!("MayPost answers a bool, not {other:?}"),
    };
    assert!(may(ADA));
    assert!(!may(BO));
}

#[test]
fn an_upgrade_has_conversations_take_the_notes_until_none_is_left_and_then_says_so() {
    let host = seeded();
    let sent = |after: Option<Vec<u8>>| {
        host.take_emissions();
        let ctx = host.exec(MockHost::env(PROGRAM));
        let left = crate::discussed::hand_over(&ctx, after).unwrap();
        let told = host.take_emissions().into_iter();
        let told = told.filter(|sent| sent.target == conversations_contract::PROGRAM);
        let ops: Vec<conversations_contract::Op> = told
            .map(|sent| abi::decode(&sent.payload).unwrap())
            .collect();
        (left, ops)
    };
    let (left, ops) = sent(None);
    assert!(left);
    assert!(
        matches!(ops.as_slice(), [conversations_contract::Op::Move { program, .. }] if program == PROGRAM),
        "{ops:?}"
    );
    loop {
        let page = held(&host, 50);
        if page.through.is_empty() {
            break;
        }
        handed(&host, page.through);
    }
    let (left, ops) = sent(Some(Vec::new()));
    assert!(!left);
    let let_go = ops.iter().any(
        |op| matches!(op, conversations_contract::Op::Register { hooks } if hooks.hand.is_none()),
    );
    assert!(let_go, "{ops:?}");
}
