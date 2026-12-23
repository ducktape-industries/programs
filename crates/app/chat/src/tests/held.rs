//! chat hands the message history it kept before conversations over: conversations takes it a
//! page at a time, the room takes no posts until its head lands, and nothing old is left.
use ::program::{MockChain, Origin};
use conversations::{Address, Notices, Resource};

use super::BO;
use crate::held::seed;
use crate::{Op, PostPolicy, Principal, Query, Reply};

const KEYS: [(&[u8], u64); 2] = [(b"ada", 1), (b"bo", 2)];

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    identity_contract::mock::answer_identity(&chain);
    chain.seat::<crate::Chat>(crate::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.register("access", 907);
    chain.register(crate::PROGRAM, 906);
    chain.register(conversations::PROGRAM, 905);
    for (key, account) in KEYS {
        chain.hold(key, account);
    }
    chain
        .submit(signed(b"ada"), crate::PROGRAM, &Op::Discuss)
        .unwrap();
    chain
}

fn open(chain: &MockChain) {
    let create = Op::CreateChannel {
        channel_id: "general".into(),
        name: "general".into(),
        post_policy: PostPolicy::Open,
    };
    chain
        .submit(signed(b"ada"), crate::PROGRAM, &create)
        .unwrap();
}

fn general() -> Resource {
    Resource::new(crate::PROGRAM, crate::discussed::ROOM, "general")
}

fn seeded(chain: &MockChain) {
    let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
    seed::message(&ctx, "general", 1, super::ADA, "the plan", None);
    seed::message(&ctx, "general", 2, BO, "agreed", Some(1));
    seed::word(&ctx, "general", "plan", 1);
    seed::word(&ctx, "general", "agreed", 2);
    seed::listener(&ctx, "general", 2);
    seed::notices(&ctx, "general", 2, Notices::Off);
    seed::open_ask(&ctx, "general", 2);
    registered_before_conversations_kept_messages(chain);
    open(chain);
}

fn registered_before_conversations_kept_messages(chain: &MockChain) {
    let register = conversations::Op::Register {
        hooks: crate::discussed::hooks(true),
    };
    let chat = Origin::Program(crate::PROGRAM.into());
    chain
        .submit(chat, conversations::PROGRAM, &register)
        .unwrap();
}

fn owned_by(chain: &MockChain, key: Vec<u8>, author: u64, kind: &str) {
    let adopt = ownership::Op::Adopt {
        items: vec![ownership::Adopted {
            key,
            owner: ownership::Party::Account(author),
            kind: Some(kind.into()),
            rule: ownership::Rule::OwnerOnly,
        }],
    };
    let chat = Origin::Program(crate::PROGRAM.into());
    chain.submit(chat, ownership::PROGRAM, &adopt).unwrap();
}

fn record(chain: &MockChain, program: &str, key: &[u8]) -> Option<ownership::Record> {
    let asked = ownership::Query::Record {
        program: program.into(),
        key: key.to_vec(),
    };
    match chain.query(ownership::PROGRAM, &asked).unwrap() {
        ownership::Reply::Record(record) => record,
        other => panic!("Record answers a record: {other:?}"),
    }
}

fn picture(chain: &MockChain) -> ::program::BlobId {
    chain
        .host(conversations::PROGRAM)
        .exec(chain.env(conversations::PROGRAM))
        .blob_put(::program::HashKind::Sha256, "emoji", b"goose")
        .unwrap()
}

fn emojis(chain: &MockChain) -> Vec<(String, Principal)> {
    let asked = conversations::Query::Emojis {
        page: crate::PageRequest::default(),
    };
    let reply: conversations::Reply = chain.query(conversations::PROGRAM, &asked).unwrap();
    let conversations::Reply::Emojis(emojis) = reply else {
        panic!("Emojis answers emoji: {reply:?}");
    };
    (emojis.items.into_iter())
        .map(|emoji| (emoji.name, emoji.added_by))
        .collect()
}

fn moved_all(chain: &MockChain) -> bool {
    let returned = chain
        .submit(signed(b"bo"), conversations::PROGRAM, &moving())
        .unwrap();
    abi::decode(&returned).unwrap()
}

fn left(chain: &MockChain) -> usize {
    let ctx = chain.host(crate::PROGRAM).query(chain.env(crate::PROGRAM));
    seed::left(&ctx)
}

fn post(id: &str) -> conversations::Op {
    conversations::Op::PostText {
        at: Address::of(general()),
        message_id: id.into(),
        text: "hello".into(),
    }
}

fn moving() -> conversations::Op {
    conversations::Op::Move {
        program: crate::PROGRAM.into(),
        limit: 3,
    }
}

fn discussable(chain: &MockChain) -> conversations::Access {
    let asked = Query::Discussable {
        kind: crate::discussed::ROOM.into(),
        id: "general".into(),
    };
    match chain.query(crate::PROGRAM, &asked).unwrap() {
        Reply::Discussable(Some(access)) => access,
        other => panic!("general is discussable: {other:?}"),
    }
}

#[test]
fn a_room_takes_posts_once_its_own_rows_land_and_its_index_goes_after() {
    let chain = chain();
    seeded(&chain);
    assert!(discussable(&chain).moving);
    assert!(
        chain
            .submit(signed(b"bo"), conversations::PROGRAM, &post("early"))
            .is_err()
    );
    let mut runs = 0;
    while discussable(&chain).moving {
        assert!(!moved_all(&chain), "the room opens before the stream ends");
        runs += 1;
        assert!(runs < 10, "the room opens");
    }
    assert!(left(&chain) > 0, "the index is let go after the room opens");
    let by_id = conversations::Query::MessageById {
        message_id: "general-2".into(),
    };
    let reply: conversations::Reply = chain.query(conversations::PROGRAM, &by_id).unwrap();
    let conversations::Reply::Message(Some(row)) = reply else {
        panic!("general-2 reads back: {reply:?}");
    };
    assert_eq!((row.seq, row.thread, row.author), (2, Some(1), BO));
    chain
        .submit(signed(b"bo"), conversations::PROGRAM, &post("now"))
        .unwrap();
    while !moved_all(&chain) {
        runs += 1;
        assert!(runs < 20, "the move ends");
    }
    assert_eq!(left(&chain), 0);
}

#[test]
fn chat_hands_its_history_to_conversations_alone() {
    let chain = chain();
    seeded(&chain);
    let held = Query::Held { limit: 10 };
    let asked: Result<Reply, _> = chain.query_as(signed(b"bo"), crate::PROGRAM, &held);
    assert!(asked.is_err());
    let asked: Reply = chain
        .query_as(
            Origin::Program(conversations::PROGRAM.into()),
            crate::PROGRAM,
            &held,
        )
        .unwrap();
    let Reply::Held(held) = asked else {
        panic!("held answers held rows");
    };
    assert_eq!(held.rows.len(), 4, "{:?}", held.rows);
    let handed = Op::Handed {
        through: held.through,
    };
    assert!(
        chain
            .submit(signed(b"bo"), crate::PROGRAM, &handed)
            .is_err()
    );
}

#[test]
fn each_message_id_and_emoji_moves_with_its_owners_record() {
    let chain = chain();
    seeded(&chain);
    {
        let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
        seed::emoji(&ctx, "duck", BO);
    }
    let message = crate::held::MESSAGE_IDS.key(&"general-2".to_owned());
    let emoji = crate::held::EMOJIS.key(&"duck".to_owned());
    owned_by(&chain, message.clone(), 2, "chat.message");
    owned_by(&chain, emoji.clone(), 2, "chat.emoji");
    let kept = [&message, &emoji].map(|key| record(&chain, crate::PROGRAM, key));
    assert!(kept.iter().all(Option::is_some), "bo owns both: {kept:?}");
    chain
        .submit(signed(b"ada"), crate::PROGRAM, &Op::Discuss)
        .unwrap();
    let goose = conversations::Op::AddEmoji {
        name: "goose".into(),
        image: picture(&chain),
    };
    let added_while_handing = chain.submit(signed(b"ada"), conversations::PROGRAM, &goose);
    assert!(
        added_while_handing.is_err(),
        "no emoji is added while chat hands its own"
    );
    assert!(!moved_all(&chain), "chat holds more than a page");
    assert_eq!(
        emojis(&chain),
        [("duck".to_owned(), BO)],
        "chat hands its emoji first"
    );
    let mut pages = 1;
    while !moved_all(&chain) {
        pages += 1;
        assert!(pages < 10, "the move ends");
    }
    for (key, before) in [&message, &emoji].into_iter().zip(kept) {
        assert_eq!(
            record(&chain, crate::PROGRAM, key),
            None,
            "chat let its key go"
        );
        assert_eq!(
            record(&chain, conversations::PROGRAM, key),
            before,
            "the record moved whole"
        );
    }
    assert_eq!(left(&chain), 0);
    chain
        .submit(signed(b"ada"), conversations::PROGRAM, &goose)
        .unwrap();
}

fn moved_by(chain: &MockChain, limit: u32) -> bool {
    let step = conversations::Op::Move {
        program: crate::PROGRAM.into(),
        limit,
    };
    let returned = chain
        .submit(signed(b"bo"), conversations::PROGRAM, &step)
        .unwrap();
    abi::decode(&returned).unwrap()
}

fn held_now(chain: &MockChain, limit: u32) -> conversations::Held {
    let asked: Reply = chain
        .query_as(
            Origin::Program(conversations::PROGRAM.into()),
            crate::PROGRAM,
            &Query::Held { limit },
        )
        .unwrap();
    let Reply::Held(held) = asked else {
        panic!("held answers held rows");
    };
    held
}

#[test]
fn each_page_starts_after_the_row_handed_last_and_never_reads_the_front_again() {
    let chain = chain();
    seeded(&chain);
    assert!(!moved_by(&chain, 1), "chat holds more than a page");
    {
        let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
        seed::notices(&ctx, "general", 1, Notices::Off);
    }
    let read_behind_the_handed_row = (held_now(&chain, 10).rows.into_iter())
        .any(|row| matches!(row, conversations::Moved::Notices { account: 1, .. }));
    assert!(
        !read_behind_the_handed_row,
        "the next page starts after the row handed last"
    );
}

#[test]
fn a_move_of_one_row_a_page_hands_every_room_whole_and_lets_its_mark_go() {
    let chain = chain();
    seeded(&chain);
    let side = Op::CreateChannel {
        channel_id: "side".into(),
        name: "side".into(),
        post_policy: PostPolicy::Open,
    };
    chain.submit(signed(b"ada"), crate::PROGRAM, &side).unwrap();
    {
        let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
        for seq in 1..=3 {
            seed::message(&ctx, "side", seq, super::ADA, "aside", None);
        }
        seed::word(&ctx, "side", "aside", 1);
    }
    let mut pages = 0;
    while !moved_by(&chain, 1) {
        pages += 1;
        assert!(pages < 100, "the move ends");
    }
    assert_eq!(left(&chain), 0);
    let ctx = chain.host(crate::PROGRAM).query(chain.env(crate::PROGRAM));
    assert_eq!(crate::held::HANDED_THROUGH.get(&ctx).unwrap(), None);
}

#[test]
fn an_upgrade_hands_the_history_over_and_ends_the_stream() {
    let mut chain = chain();
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    seeded(&chain);
    chain
        .submit(signed(b"ada"), crate::PROGRAM, &Op::Discuss)
        .unwrap();
    for _ in 0..12 {
        chain
            .submit(signed(b"bo"), crate::PROGRAM, &Op::CarryOn)
            .unwrap();
    }
    assert_eq!(left(&chain), 0);
    assert!(!discussable(&chain).moving);
    let goose = conversations::Op::AddEmoji {
        name: "goose".into(),
        image: picture(&chain),
    };
    chain
        .submit(signed(b"ada"), conversations::PROGRAM, &goose)
        .expect("chat hands nothing any more, so an emoji is added");
}
