//! The waits agents kept before each call brought its own end: an upgrade says once to each open
//! conversation how what it waited for stands, tells a closed one nothing, and leaves no row of any,
//! whoever the agent was.
use super::*;
use crate::state::{ARMED, MESSAGE_WAITS, MESSAGE_WAITS_AT, WAIT_COUNT, WAITING, WAITS, WATCHED};
use crate::waits::{WaitRow, cleared_page};
use crate::{Until, WaitFor};

const ROWS: [&[u8]; 9] = [
    b"wait/",
    b"waiting/",
    b"wait-wake/",
    b"wake-wait/",
    b"wait-message/",
    b"wait-message-at/",
    b"wait-watched/",
    b"armed/",
    b"not-over/",
];

fn told(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .map(|body| body.text())
        .filter(|text| text.starts_with("harness waits-gone"))
        .collect()
}

fn left(ctx: &::program::ExecCtx) -> usize {
    let of_a_wait =
        |key: &[u8]| ROWS.iter().any(|row| key.starts_with(row)) || key == b"wait-count";
    let rows = ctx.scan(::program::Range::prefix(Vec::new()));
    rows.iter().filter(|row| of_a_wait(&row.key)).count()
}

#[test]
fn each_open_conversation_hears_once_how_its_waits_stand_and_every_row_goes() {
    let world = world();
    let chain = &world.chain;
    let closed = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let words = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, words, "end_turn");
    let open = super::places::renewed(&world);
    assert!(thread_row(chain, closed).closed);
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    let merged = || WaitFor::Settled {
        repo: "notes".into(),
        n: 4,
        until: Until::Merged,
    };
    let message = || WaitFor::Message {
        channel: "general".into(),
        from: Some(7),
        mentions_me: false,
    };
    let kept = [
        (1, open, merged()),
        (2, open, message()),
        (3, closed, WaitFor::Height { height: 90 }),
    ];
    for (id, thread, event) in kept {
        let row = WaitRow {
            id,
            agent: world.agent,
            thread,
            made: 2,
            event,
            ended: None,
        };
        WAITS.put(&ctx, &id, &row);
        WAITING.insert(&ctx, &(world.agent, id));
        ARMED.insert(&ctx, &(thread, id));
    }
    MESSAGE_WAITS.insert(&ctx, &(world.agent, ("general".into(), 2)));
    MESSAGE_WAITS_AT.insert(&ctx, &("general".into(), world.agent, 2));
    WAIT_COUNT.put(&ctx, &3);
    let mut pages = 0;
    let mut next = cleared_page(&ctx, None, 2).unwrap();
    while next.is_some() {
        pages += 1;
        assert!(pages < 20, "the walk ends");
        next = cleared_page(&ctx, next, 2).unwrap();
    }
    let [said] = told(chain, open).try_into().unwrap();
    assert!(said.contains("change 4 in notes to be merged"), "{said}");
    assert!(
        said.contains("chat channel general: no longer watched"),
        "{said}"
    );
    assert!(told(chain, closed).is_empty());
    assert_eq!(left(&ctx), 0, "no row of a wait is left");
}

fn waits_watching(ctx: &::program::ExecCtx, world: &World, thread: u64, id: u64, channel: &str) {
    let row = WaitRow {
        id,
        agent: world.agent,
        thread,
        made: 2,
        event: WaitFor::Message {
            channel: channel.into(),
            from: None,
            mentions_me: false,
        },
        ended: None,
    };
    WAITS.put(ctx, &id, &row);
    WATCHED.insert(ctx, &id);
    ARMED.insert(ctx, &(thread, id));
}

#[test]
fn a_watch_ends_where_conversations_knows_the_room_and_an_unknown_room_refuses_no_run() {
    const WATCHERS: store::Map<(String, u64), u64> = store::Map::new("watcher/");
    const WATCHING: store::Set<(u64, String)> = store::Set::new("watching/");
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let words = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, words, "end_turn");
    let there = chain.host(::conversations::PROGRAM);
    let kept = there.exec(chain.env(::conversations::PROGRAM));
    let general = chat::room("general").key();
    WATCHERS.put(&kept, &(general.clone(), world.agent), &2);
    WATCHING.insert(&kept, &(world.agent, general));
    let watched = || {
        let asked = ::conversations::Query::Watching {
            account: world.agent,
            page: store::PageRequest::every(),
        };
        match chain.query(::conversations::PROGRAM, &asked).unwrap() {
            ::conversations::Reply::Watching(page) => page.items.len(),
            _ => panic!("Watching answers with what is watched"),
        }
    };
    assert_eq!(watched(), 1);
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    waits_watching(&ctx, &world, thread, 1, "general");
    waits_watching(&ctx, &world, thread, 2, "gone");
    store::REACHED.remove(&ctx, &"waits cleared".to_owned());

    chain.submit(signed(BO), PROGRAM, &Op::CarryOn).unwrap();
    assert_eq!(watched(), 0);
    let [said] = told(chain, thread).try_into().unwrap();
    assert!(
        said.contains("chat channel gone: no longer watched"),
        "{said}"
    );
}

#[test]
fn the_wait_of_an_agent_that_acts_no_more_does_not_stop_the_walk() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let words = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, words, "end_turn");
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    waits_watching(&ctx, &world, thread, 1, "general");
    store::REACHED.remove(&ctx, &"waits cleared".to_owned());
    let revoke = identity::Op::Revoke {
        account: world.agent,
    };
    identity_op(chain, ADA, revoke).unwrap();

    chain.submit(signed(BO), PROGRAM, &Op::CarryOn).unwrap();
    for height in 4..12 {
        chain.at(height, 0);
    }
    let host = chain.host(PROGRAM);
    assert_eq!(
        left(&host.exec(chain.env(PROGRAM))),
        0,
        "the walk passed it"
    );
    assert_eq!(told(chain, thread).len(), 1);
    assert!(called(chain).is_empty(), "nobody asks for a revoked agent");
}

#[test]
fn an_upgrade_tells_an_agent_of_its_waits_with_every_long_walk_still_to_do() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let words = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, words, "end_turn");
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    let row = WaitRow {
        id: 1,
        agent: world.agent,
        thread,
        made: 2,
        event: WaitFor::Height { height: 90 },
        ended: None,
    };
    WAITS.put(&ctx, &1, &row);
    ARMED.insert(&ctx, &(thread, 1));
    for each in crate::upgrade::MOVES {
        store::REACHED.remove(&ctx, &each.name.to_owned());
    }

    chain.submit(signed(BO), PROGRAM, &Op::CarryOn).unwrap();
    // Conversations stands in the line of walks too, so harness's next turn may be a block later.
    let is_told = (4..12).any(|height| {
        chain.at(height, 0);
        !told(chain, thread).is_empty()
    });
    assert!(is_told, "nobody was told");
    let [said] = told(chain, thread).try_into().unwrap();
    assert!(said.contains("block 90: no longer watched"), "{said}");
    let ctx = host.exec(chain.env(PROGRAM));
    for each in &crate::upgrade::MOVES[2..] {
        let reached = store::REACHED.get(&ctx, &each.name.to_owned()).unwrap();
        assert_eq!(reached, None, "{} went first", each.name);
    }
}
