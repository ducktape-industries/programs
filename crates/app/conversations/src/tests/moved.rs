//! A program hands its older history over: Move writes each page the program holds and has it let
//! the page go, the conversation refuses posts and reads until its program says it moved, and the
//! rows read back as posted ones do, with their threads, reactions and choices.
use ::program::{MockChain, Origin, Principal};

use super::rooms::{self, KIND, ROOMS, RoomsOp, Row};
use crate::{
    Access, Address, Moved, MsgRow, Notices, Op, PageRequest, Posting, Query, Reaction, Reply,
    Resource, parse_message,
};

const ADA: &[u8] = b"ada-key";
const BO: &[u8] = b"bo-key";

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    identity_contract::mock::answer_identity(&chain);
    chain.seat::<crate::Conversations>(crate::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.register(crate::PROGRAM, 900);
    rooms::seat(&mut chain);
    for (key, number) in [(ADA, 1), (BO, 2)] {
        chain.hold(key.to_vec(), number);
    }
    chain
}

fn general() -> Resource {
    Resource::new(ROOMS, KIND, "general")
}

fn row(seq: u64, author: u64, text: &str, thread: Option<u64>) -> MsgRow {
    MsgRow {
        root_key: general().key(),
        seq,
        message_id: format!("old-{seq}"),
        height: seq,
        time: 1_000 + seq,
        blocks: parse_message(text),
        thread,
        ..MsgRow::by(Principal::Account(author))
    }
}

fn history() -> Vec<Moved> {
    let root = MsgRow {
        reply_count: 1,
        last_reply_seq: Some(2),
        reactions: vec![Reaction {
            emoji: "👍".into(),
            count: 1,
            reacted_by_me: false,
        }],
        ..row(1, 1, "the plan #design", None)
    };
    vec![
        Moved::Message {
            row: root,
            in_timeline: false,
            client: Some("ducktape-app/0.1.0".into()),
        },
        Moved::Message {
            row: row(2, 2, "agreed", Some(1)),
            in_timeline: false,
            client: None,
        },
        Moved::Reaction {
            resource: general(),
            seq: 1,
            emoji: "👍".into(),
            by: Principal::Account(2),
        },
        Moved::Notices {
            resource: general(),
            account: 2,
            notices: Notices::Off,
        },
        Moved::Saved {
            resource: general(),
            account: 2,
            at: 1_500,
            seq: 1,
        },
    ]
}

fn hold(chain: &MockChain, rows: Vec<Moved>) {
    let held = RoomsOp::Hold { rows };
    chain
        .submit(Origin::Program(ROOMS.into()), ROOMS, &held)
        .unwrap();
}

fn run(chain: &MockChain, key: &[u8], op: &Op) -> Result<(), String> {
    chain
        .submit(Origin::Signed(key.to_vec()), crate::PROGRAM, op)
        .map(drop)
        .map_err(|refusal| refusal.code)
}

fn moving() -> Op {
    Op::Move {
        program: ROOMS.into(),
        limit: 2,
    }
}

fn post(text: &str) -> Op {
    Op::Post {
        at: Address::of(general()),
        message_id: format!("new-{text}"),
        blocks: parse_message(text),
        in_timeline: false,
    }
}

fn roots(chain: &MockChain) -> Result<Vec<MsgRow>, String> {
    let asked = Query::Roots {
        at: Address::of(general()),
        viewer: vec![],
        page: PageRequest::every(),
    };
    match chain.query_as(Origin::Signed(BO.to_vec()), crate::PROGRAM, &asked) {
        Ok(Reply::Roots(page)) => Ok(page.items),
        Ok(other) => panic!("Roots answers roots, not {other:?}"),
        Err(refusal) => Err(refusal.code),
    }
}

fn opened(chain: &MockChain, moving: bool) {
    let access = Access {
        moving,
        posting: Posting::Anyone,
        ..Access::OPEN
    };
    rooms::open_on(chain, "general", access, Principal::Account(1));
}

#[test]
fn a_moving_conversation_takes_no_posts_and_no_reads_until_its_history_lands() {
    let chain = chain();
    opened(&chain, true);
    hold(&chain, history());
    assert_eq!(run(&chain, BO, &post("early")), Err("wrong_state".into()));
    assert_eq!(roots(&chain), Err("wrong_state".into()));
    run(&chain, BO, &moving()).unwrap();
    assert_eq!(roots(&chain), Err("wrong_state".into()));
    run(&chain, BO, &moving()).unwrap();
    run(&chain, BO, &moving()).unwrap();
    let roots = roots(&chain).unwrap();
    let [root] = roots.as_slice() else {
        panic!("one root: {roots:?}");
    };
    assert_eq!((root.seq, root.reply_count), (1, 1));
    assert_eq!(root.tags, vec!["design".to_owned()]);
    run(&chain, ADA, &post("now")).unwrap();
    let heads = Query::Heads {
        resources: vec![general()],
    };
    let heads: Reply = chain.query(crate::PROGRAM, &heads).unwrap();
    assert_eq!(heads, Reply::Heads(vec![(general(), 3)]));
}

#[test]
fn a_conversation_its_program_has_not_told_reads_as_the_program_answers_it() {
    let chain = chain();
    let open = RoomsOp::Open {
        id: "general".into(),
        row: Row {
            access: Access {
                moving: true,
                posting: Posting::Anyone,
                ..Access::OPEN
            },
            opener: Principal::Account(1),
            posters: Vec::new(),
            archived: false,
        },
    };
    chain
        .submit(Origin::Program(ROOMS.into()), ROOMS, &open)
        .unwrap();
    hold(&chain, history());
    assert_eq!(roots(&chain), Err("wrong_state".into()));
    let asked = Query::Access {
        resource: general(),
    };
    let told: Reply = chain.query(crate::PROGRAM, &asked).unwrap();
    assert!(matches!(told, Reply::Access(Some(access)) if access.moving));
    let mut runs = 0;
    while roots(&chain).is_err() {
        run(&chain, BO, &moving()).unwrap();
        runs += 1;
        assert!(runs < 10, "the move ends");
    }
    assert_eq!(roots(&chain).unwrap().len(), 1);
}

#[test]
fn moved_rows_read_back_as_posted_ones() {
    let chain = chain();
    opened(&chain, true);
    hold(&chain, history());
    for _ in 0..3 {
        run(&chain, ADA, &moving()).unwrap();
    }
    let thread = Query::Thread {
        resource: general(),
        root_seq: 1,
        viewer: vec![],
        page: PageRequest::every(),
    };
    let Reply::Thread { root, replies } = chain.query(crate::PROGRAM, &thread).unwrap() else {
        panic!("Thread answers a thread");
    };
    assert_eq!(root.map(|row| row.message_id), Some("old-1".into()));
    let replies: Vec<_> = replies.items.iter().map(|row| row.seq).collect();
    assert_eq!(replies, vec![2]);
    let by_id = Query::MessageById {
        message_id: "old-2".into(),
    };
    let Reply::Message(Some(reply)) = chain.query(crate::PROGRAM, &by_id).unwrap() else {
        panic!("old-2 reads back by its id");
    };
    assert_eq!(reply.thread, Some(1));
    let reactors = Query::Reactors {
        resource: general(),
        seqs: vec![1],
    };
    let Reply::Reactors(reacted) = chain.query(crate::PROGRAM, &reactors).unwrap() else {
        panic!("Reactors answers reactors");
    };
    assert_eq!(reacted.len(), 1, "{reacted:?}");
    let search = Query::TextSearch {
        text: "plan".into(),
        viewer: vec![],
        resource: None,
        page: PageRequest::every(),
    };
    let Reply::TextHits(hits) = chain.query(crate::PROGRAM, &search).unwrap() else {
        panic!("TextSearch answers hits");
    };
    let hits: Vec<_> = hits.items.iter().map(|row| row.seq).collect();
    assert_eq!(hits, vec![1]);
}

#[test]
fn a_move_with_nothing_held_changes_nothing() {
    let chain = chain();
    opened(&chain, false);
    run(&chain, ADA, &moving()).unwrap();
    assert_eq!(roots(&chain), Ok(vec![]));
}

#[test]
fn a_program_hands_only_rows_of_its_own_resources() {
    let chain = chain();
    opened(&chain, true);
    let elsewhere = Moved::Listener {
        resource: Resource::new("elsewhere", KIND, "general"),
        account: 2,
        since: 1,
    };
    hold(&chain, vec![elsewhere]);
    assert_eq!(run(&chain, ADA, &moving()), Err("invalid_input".into()));
}

#[test]
fn an_id_its_program_still_holds_is_taken_by_no_new_post() {
    let chain = chain();
    opened(&chain, true);
    let side = Access {
        posting: Posting::Anyone,
        ..Access::OPEN
    };
    rooms::open_on(&chain, "side", side, Principal::Account(1));
    hold(&chain, history());
    let taking = |id: &str| Op::Post {
        at: Address::of(Resource::new(ROOMS, KIND, "side")),
        message_id: id.into(),
        blocks: parse_message("mine now"),
        in_timeline: false,
    };
    assert_eq!(
        run(&chain, BO, &taking("old-1")),
        Err("already_exists".into())
    );
    for _ in 0..3 {
        run(&chain, ADA, &moving()).unwrap();
    }
    assert_eq!(
        run(&chain, BO, &taking("old-1")),
        Err("already_exists".into())
    );
    run(&chain, BO, &taking("fresh-1")).unwrap();
    let by_id = Query::MessageById {
        message_id: "old-1".into(),
    };
    let Reply::Message(Some(old)) = chain.query(crate::PROGRAM, &by_id).unwrap() else {
        panic!("old-1 reads back by its id");
    };
    assert_eq!(old.root_key, general().key());
}
