//! The page and its rules, over a fake host.
use abi::open::Open;
use programs_role::{Came, Course, Op, Step};
use validators_role::{Contract as Valset, Motion, Part, Request, VoteStands};
use view::methods::{Description, ProgramDescribe, Submit};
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
        validators_role::Op::Propose { motion, note, .. } => (motion, note),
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
        Op::Schedule { changes, .. } => changes,
        Op::Own { .. } => Vec::new(),
        other => panic!("unexpected op: {other:?}"),
    });
    changes.collect()
}

/// The program that takes the network's votes.
const VALSET: &str = "valset";
const REQUEST: u64 = 41;

fn approvals_answers(cx: &TestAppContext, asked: impl Fn() -> Vec<VoteStands> + 'static) {
    cx.host()
        .handle::<Query<approvals_trait::Asked>>(move |query| {
            let approvals_trait::Query::Open { program, key } = query;
            assert_eq!(program, VALSET);
            let (id, who) = key.split_once('/').expect("a motion and whom it asks");
            let who: u64 = who.parse().expect("an account");
            let waits = |vote: &VoteStands| {
                let request = vote.asked.as_ref();
                let is_waited_on = request.is_some_and(|asked| asked.waits_on.contains(&who));
                abi::hex(&vote.id) == id && is_waited_on
            };
            let is_asked = asked().iter().any(waits);
            let number = || abi::decode(&abi::encode(&REQUEST)).unwrap();
            Ok(approvals_trait::Reply::Open(is_asked.then(number)))
        });
}

/// A vote for `motion` that nobody cast yet and nobody was asked for.
fn vote_on(motion: &Motion) -> VoteStands {
    let motion = Open::of(motion);
    VoteStands {
        id: abi::unhex(&open::id(motion.bytes())).expect("a vote's id is hex"),
        motion: Some(motion),
        voters: Vec::new(),
        from: None,
        asked: None,
        passed: None,
    }
}

fn request(motion: &Motion, note: String, waits_on: Vec<u64>) -> VoteStands {
    let asked = Request {
        by: READER,
        note,
        waits_on,
        declined: Vec::new(),
    };
    VoteStands {
        asked: Some(asked),
        ..vote_on(motion)
    }
}

fn what_it_does(vote: &VoteStands) -> Motion {
    let motion = vote.motion.as_ref().and_then(|motion| motion.read());
    motion.expect("a vote the test made")
}

/// The change `step` makes at block `height`.
fn due(height: u64, step: Step, by: Option<u64>) -> Course {
    Course {
        height,
        change: step.change,
        by,
        asked: None,
        source: None,
        came: Came::Waits { after: step.after },
    }
}

/// Each program of the network reads the ops of the role it fills, those of its links among them.
fn programs_describe(cx: &TestAppContext) {
    cx.host().handle::<ProgramDescribe>(|(program, op)| {
        let is_read = match program.as_str() {
            abi::role::HALO => abi::decode::<halo_role::Op>(&op).is_ok(),
            abi::role::PROGRAMS => abi::decode::<Op>(&op).is_ok(),
            _ => abi::decode::<crosspond_role::Op>(&op).is_ok(),
        };
        Ok(is_read.then(|| Description {
            title: String::new(),
            fields: Vec::new(),
        }))
    });
}
