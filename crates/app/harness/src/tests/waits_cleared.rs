//! The waits agents kept before each call brought its own end: an upgrade says once to each open
//! conversation how what it waited for stands, tells a closed one nothing, and leaves no row of any.
use super::*;
use crate::state::{ARMED, MESSAGE_WAITS, MESSAGE_WAITS_AT, WAIT_COUNT, WAITING, WAITS};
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
    while cleared_page(&ctx, 2).unwrap() {
        pages += 1;
        assert!(pages < 20, "the walk ends");
    }
    let [said] = told(chain, open).try_into().unwrap();
    assert!(said.contains("change 4 in notes to be merged"), "{said}");
    assert!(
        said.contains("chat channel general: no longer watched"),
        "{said}"
    );
    assert!(told(chain, closed).is_empty());
    let left = ctx.scan(::program::Range::prefix(Vec::new()));
    let of_a_wait =
        |key: &[u8]| ROWS.iter().any(|row| key.starts_with(row)) || key == b"wait-count";
    let left: Vec<_> = left.into_iter().filter(|row| of_a_wait(&row.key)).collect();
    assert!(left.is_empty(), "{} rows are left", left.len());
}
