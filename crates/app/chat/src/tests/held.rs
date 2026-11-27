//! chat hands the message history it kept before conversations over: conversations takes it a
//! page at a time, the room takes no posts until its head lands, and nothing old is left.
use ::program::{MockChain, Origin};
use conversations::{Address, Notices, Resource};

use super::BO;
use crate::held::seed;
use crate::{Op, PostPolicy, Query, Reply};

const KEYS: [(&[u8], u64); 2] = [(b"ada", 1), (b"bo", 2)];

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn chain() -> MockChain {
    let mut chain = MockChain::default();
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
    seed::listener(&ctx, "general", 2);
    seed::notices(&ctx, "general", 2, Notices::Off);
    seed::open_ask(&ctx, "general", 2);
    open(chain);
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
fn a_room_moves_whole_and_takes_posts_once_its_head_lands() {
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
        chain
            .submit(signed(b"bo"), conversations::PROGRAM, &moving())
            .unwrap();
        runs += 1;
        assert!(runs < 10, "the move ends");
    }
    assert_eq!(left(&chain), 0);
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
    chain
        .submit(signed(b"bo"), conversations::PROGRAM, &moving())
        .unwrap();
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
