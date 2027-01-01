//! A call whose tool harness keeps nothing of, as every call of an agent it doesn't run is: written
//! down in the tool's words, for what reading that one tool takes.
use super::external::{keeper, opened_outside};
use super::gists::{called, told, turn, uses};
use super::*;
use crate::GistTold;
use crate::schema::tests::{listed, module, packed, tooled};

const CALLS: [&str; 3] = ["first", "second", "third"];

fn running_beside(others: &[String]) -> World {
    let mut world = world();
    world.chain.seat::<programs::Programs>(programs::PROGRAM);
    let mut codes = vec![
        (files::PROGRAM, tooled::<files::Files>()),
        (chat::PROGRAM, tooled::<chat::Chat>()),
        (
            ::conversations::PROGRAM,
            packed::<::conversations::Conversations>(),
        ),
        (PROGRAM, packed::<Harness>()),
    ];
    codes.extend(others.iter().map(|other| (other.as_str(), module(&[]))));
    listed(&world.chain, &codes);
    world
}

/// What harness reads of its own rows as it writes the calls down, and what it tells of them.
fn written_down(others: &[String]) -> (u64, Vec<Vec<GistTold>>) {
    let world = running_beside(others);
    let thread = opened_outside(&world, ADA, keeper(&world));
    let reads_chat = |call| uses(call, "chat_messages", json!({ "channel": "general" }));
    let record = Op::Record {
        thread,
        from: 0,
        bodies: vec![turn(CALLS.map(reads_chat).into())],
        forming: None,
    };
    let host = world.chain.host(PROGRAM);
    let read = || {
        let work = host.borrow().work;
        work.gets + work.scans
    };
    let before = read();
    world.chain.submit(signed(ADA), PROGRAM, &record).unwrap();
    (read() - before, told(&world.chain, thread, 1))
}

#[test]
fn a_call_is_told_in_its_tools_words_for_the_same_reads_however_many_programs_run() {
    let (read, told) = written_down(&[]);
    let looks = Some(ToolKind::Looks);
    let reading = CALLS.map(|call| called(call, 0, "reading chat", looks));
    assert_eq!(told, [reading]);
    let others: Vec<String> = (0..40).map(|n| format!("example/app-{n}")).collect();
    assert_eq!(written_down(&others), (read, told));
}
