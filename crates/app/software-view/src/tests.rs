//! The page and its rules, over a fake host.
use abi::open::Open;
use programs::{Op, Step};
use valset::{Motion, Part, Valset};
use view::methods::Submit;
use view::prelude::Query;
use view::testing::TestAppContext;
use vote_view::open;

use computers::READER;

mod adding;
mod computers;
mod names;
mod pack;
mod page;

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn reads(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

fn says(cx: &TestAppContext, words: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(words))
}

fn is_busy(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.busy
}

fn has_none(cx: &TestAppContext, ids: &[&str]) {
    for id in ids {
        assert!(cx.find(id).is_none(), "{id}: {:?}", cx.texts());
    }
}

/// Every vote a press started, in order, with what whoever approves it reads.
fn started(cx: &TestAppContext) -> Vec<(Motion, String)> {
    let sent = cx.host().requests::<Submit<Valset>>().into_iter();
    let sent = sent.map(|op| match op {
        valset::Op::Ask { motion, note } => (motion, note),
        op => panic!("the page starts votes and casts none: {op:?}"),
    });
    sent.collect()
}

fn asked(cx: &TestAppContext) -> Vec<Motion> {
    started(cx).into_iter().map(|(motion, _)| motion).collect()
}

/// What a vote does to the programs that run, by the change each of them gets.
fn steps(motion: &Motion) -> Vec<Step> {
    let motions = match motion {
        Motion::Together(parts) => parts.iter().map(Part::motion).collect(),
        one => vec![one.clone()],
    };
    let ops = motions.into_iter().filter_map(|motion| match motion {
        Motion::Role { role, op } if role == abi::role::PROGRAMS => Some(op),
        _ => None,
    });
    let changes = ops.flat_map(|op| match abi::decode(&op).unwrap() {
        Op::ScheduleTogether { changes, .. } => changes,
        Op::Own { .. } => Vec::new(),
        other => panic!("unexpected op: {other:?}"),
    });
    changes.collect()
}

const REQUEST: u64 = 41;

fn approvals_answers(cx: &TestAppContext, asked: impl Fn() -> Vec<valset::Asked> + 'static) {
    cx.host()
        .handle::<Query<approvals_contract::Contract>>(move |query| {
            let approvals_contract::Query::Choice { program, key } = query else {
                panic!("unexpected query: {query:?}");
            };
            assert_eq!(program, valset::PROGRAM);
            let (id, who) = key.split_once('/').expect("a motion and whom it asks");
            let who: u64 = who.parse().expect("an account");
            let waits = |asked: &valset::Asked| {
                open::id(asked.motion.bytes()) == id && asked.waits_on.contains(&who)
            };
            let is_asked = asked().iter().any(waits);
            Ok(approvals_contract::Reply::Choice(
                is_asked.then_some(REQUEST),
            ))
        });
}

fn request(motion: &Motion, note: String, waits_on: Vec<u64>) -> valset::Asked {
    valset::Asked {
        motion: Open::of(motion),
        by: READER,
        note,
        waits_on,
        declined: Vec::new(),
    }
}
