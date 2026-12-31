//! What a conversation holds now: the answers it owes, then what it started, then what it booked, and of a
//! private one only that something runs.
use super::gists::{kept, turn as says, uses};
use super::schedule::{entry_of, schemed, turn};
use super::sight::{alone, asked_as};
use super::*;
use crate::{Holding, WORKS_PRIVATELY};

const COMMAND: &str = "cargo test, in the harbour";

fn held(world: &World, reader: &[u8], thread: u64, page: PageRequest) -> Vec<Holding> {
    let asked = Query::Holds { thread, page };
    let Reply::Holds(rows) = asked_as(world, reader, &asked) else {
        panic!("Holds answers what a conversation holds")
    };
    let read = rows.items.iter().map(|held| held.read());
    read.map(|held| held.expect("a kind this build knows"))
        .collect()
}

fn runs_a_command(chain: &MockChain, thread: u64, call: &str) {
    kept(
        chain,
        thread,
        vec![says(vec![uses(call, "bash", json!({ "command": "ls" }))])],
    );
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    let seq = crate::state::THREADS
        .get(&ctx, &thread)
        .unwrap()
        .unwrap()
        .frames;
    crate::state::CALL_POSITIONS.put(&ctx, &(thread, call.to_owned()), &(seq, 0));
    let does = crate::public_activity::Does {
        words: COMMAND.into(),
        kind: Some(crate::ToolKind::Runs),
        icon: None,
    };
    let stream = crate::threads::Streaming {
        watch: 4,
        call: call.into(),
        does: Some(does),
        made: 3,
    };
    crate::threads::listen(&ctx, thread, stream);
}

#[test]
fn a_conversation_holds_what_it_owes_then_what_runs_then_what_it_booked() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "is the pier open?", Some(WINDOW));
    let note = json!({ "note_to_self": { "text": "Ask the pier again." } });
    let later = json!({ "height": 900, "program": PROGRAM, "op": note });
    turn(&world, 3, &[("later", "schedule_run", later)]);
    let entry = entry_of(chain, thread, "later");
    chain.at(10, 10_000);
    runs_a_command(chain, thread, "b1");

    let every = held(&world, ADA, thread, PageRequest::every());
    let [owes, runs, booked] = &every[..] else {
        panic!("three things: {every:?}")
    };
    let Holding::Owes { owed, .. } = owes else {
        panic!("the answer it owes comes first: {owes:?}")
    };
    assert_eq!(owed.message_id, "m1");
    let command = Holding::Runs {
        call: "b1".into(),
        doing: COMMAND.into(),
        kind: Some(crate::ToolKind::Runs),
        since: Some(10_000),
    };
    assert_eq!(*runs, command);
    let run = Holding::Booked {
        entry,
        height: 900,
        time: None,
        note: Some("Ask the pier again.".into()),
    };
    assert_eq!(*booked, run);
    assert_eq!(
        held(&world, ADA, thread, PageRequest::first(1)),
        std::slice::from_ref(owes)
    );
}

#[test]
fn a_command_of_private_work_is_told_to_others_without_its_words() {
    let world = world();
    let private = alone(&world);
    world.post(ADA, &private, "ask", "Do I earn too little?");
    let thread = world.threads()[0].id;
    runs_a_command(&world.chain, thread, "b1");
    let doing = |reader| {
        let held = held(&world, reader, thread, PageRequest::every());
        held.into_iter().find_map(|held| match held {
            Holding::Runs { doing, .. } => Some(doing),
            _ => None,
        })
    };
    assert_eq!(doing(ADA).as_deref(), Some(COMMAND));
    assert_eq!(doing(BO).as_deref(), Some(WORKS_PRIVATELY));

    let exec = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    let work = crate::UnderWay {
        ticket: 8,
        program: "x/jobs".into(),
        waiter: crate::Waiter::call(thread, "b1", 0),
        agent: world.agent,
        conversation: Some(thread),
        tool: Some("bash".into()),
        about: Some("@x/jobs/8".into()),
        since: 1,
    };
    crate::under_way::UNDER_WAY.put(&exec, &work.ticket, &work);
    crate::under_way::UNDER_WAY_IN.insert(&exec, &(thread, work.ticket));
    let about = |reader| {
        let held = held(&world, reader, thread, PageRequest::every());
        held.into_iter().find_map(|held| match held {
            Holding::Awaits { about, .. } => Some(about),
            _ => None,
        })
    };
    assert_eq!(about(ADA), Some(work.about));
    assert_eq!(about(BO), Some(None));
}

#[test]
fn a_conversation_that_answered_all_and_waits_for_nothing_holds_nothing() {
    let world = schemed();
    let thread = world.opened("m1", "hello", Some(WINDOW));
    world.chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Hi." }]);
    model_says(&world.chain, said, "end_turn");
    let every = held(&world, ADA, thread, PageRequest::every());
    assert!(every.is_empty(), "{every:?}");
}
