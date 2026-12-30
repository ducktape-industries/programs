//! Parts held on lines beyond a thread's own request parts: the close and summarize parts on lines
//! named by wire and target, an upgrade putting parts sealed before lines back on their lines, and
//! how the parts from before a summary and those of closed conversations are let go.
use ::program::{HashKind, MockHost};

use super::*;
use crate::Asking;
use crate::leaving::{BOOKED_FOR, LEAVING, LET_GO_A_BLOCK, Leaving};
use crate::pictures::{Picture, PictureSource};
use crate::state::{CALL_POSITIONS, PICTURES, SEALED, SEALED_PARTS, THREADS};
use crate::turns::{held_on, sealed_line};

fn held_under(chain: &MockChain, under: &[u8]) -> Vec<(Vec<u8>, BlobId)> {
    let host = chain.host(PROGRAM).borrow();
    host.lines
        .iter()
        .filter(|((holder, at), _)| holder == PROGRAM && at.starts_with(under))
        .map(|((_, at), id)| (at.clone(), *id))
        .collect()
}

fn summarizing(world: &World) -> u64 {
    let chain = &world.chain;
    let thread = world.opened("m1", "remember the plan", Some(2_000));
    chain.at(3, 0);
    model_says_after(
        chain,
        json!([{ "type": "text", "text": "Noted." }]),
        "end_turn",
        1000,
    );
    world.mention("m2", "and now?");
    thread
}

fn released_alone(chain: &MockChain, mine: &[u8], before: &[(Vec<u8>, BlobId)]) {
    let host = chain.host(PROGRAM);
    let exec = host.exec(MockHost::env(PROGRAM));
    for (_, id) in before {
        let (kind, body) = {
            let state = host.borrow();
            let blob = &state.blobs[id];
            (blob.kind.clone(), blob.body.clone())
        };
        exec.blob_put(HashKind::Sha256, kind, body).unwrap();
    }
    exec.blob_release_lines(mine.to_vec());
    assert!(held_under(chain, mine).is_empty());
}

#[test]
fn the_close_and_summarize_parts_are_held_on_their_wires_lines() {
    let world = world();
    summarizing(&world);
    let chain = &world.chain;
    assert_eq!(held_under(chain, b"const/close/").len(), 1);
    assert_eq!(held_under(chain, b"const/summarize/").len(), 1);
}

fn held_again(chain: &MockChain) {
    let walk = "sealed parts on lines".to_owned();
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    store::REACHED.remove(&run(), &walk);
    let ended = || store::REACHED.get(&run(), &walk).unwrap() == Some(store::MoveReached::End);
    while !ended() {
        chain.submit(signed(ADA), PROGRAM, &Op::CarryOn).unwrap();
    }
}

#[test]
fn the_walk_puts_parts_sealed_before_lines_back_on_their_threads_lines() {
    let world = world();
    let thread = summarizing(&world);
    let chain = &world.chain;
    let mine = [thread.to_be_bytes().as_slice(), b"/sealed/"].concat();
    let before = held_under(chain, &mine);
    assert!(
        !before.is_empty(),
        "the summary request is made of sealed parts"
    );
    released_alone(chain, &mine, &before);
    held_again(chain);
    assert_eq!(held_under(chain, &mine), before);
    held_again(chain);
    assert_eq!(held_under(chain, &mine), before);
}

#[test]
fn a_part_goes_back_on_its_line_with_none_of_its_bytes_read() {
    let world = world();
    let thread = summarizing(&world);
    let chain = &world.chain;
    let mine = [thread.to_be_bytes().as_slice(), b"/sealed/"].concat();
    let before = held_under(chain, &mine);
    released_alone(chain, &mine, &before);
    let host = chain.host(PROGRAM);
    let read_so_far = host.borrow().work.blob_gets;
    let exec = host.exec(MockHost::env(PROGRAM));
    crate::relined::hold_page(&exec, thread).unwrap();
    assert_eq!(held_under(chain, &mine), before);
    assert_eq!(host.borrow().work.blob_gets, read_so_far);
}

#[test]
fn hold_sealed_sets_a_closed_idle_threads_sealed_rows_leaving_and_holds_nothing() {
    let world = world();
    let thread = summarizing(&world);
    let chain = &world.chain;
    let mine = [thread.to_be_bytes().as_slice(), b"/sealed/"].concat();
    let before = held_under(chain, &mine);
    assert!(
        !before.is_empty(),
        "the summary request is made of sealed parts"
    );
    released_alone(chain, &mine, &before);
    let host = chain.host(PROGRAM);
    let exec = host.exec(MockHost::env(PROGRAM));
    let mut row = THREADS.get(&exec, &thread).unwrap().unwrap();
    row.closed = true;
    row.asking = Asking::Idle;
    THREADS.put(&exec, &thread, &row);
    let kept = SEALED.scan(&exec, SEALED.prefix_of(&thread)).unwrap();
    assert!(
        !kept.is_empty(),
        "a thread closed before lines kept its sealed rows"
    );
    held_again(chain);
    assert!(
        held_under(chain, &mine).is_empty(),
        "a closed thread's parts are not held"
    );
    chain.at(5, 0);
    let exec = host.exec(MockHost::env(PROGRAM));
    let left = SEALED.scan(&exec, SEALED.prefix_of(&thread)).unwrap();
    assert!(
        left.is_empty(),
        "a closed idle thread lets go of its sealed rows"
    );
}

#[test]
fn each_part_sealed_after_a_summary_lets_go_of_one_from_before_it_and_a_close_of_all() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "remember the plan", Some(2_000));
    for (height, next) in [(3, "m2"), (4, "m3"), (5, "m4")] {
        chain.at(height, 0);
        let said = json!([{ "type": "text", "text": format!("Noted before {next}.") }]);
        model_says(chain, said, "end_turn");
        world.mention(next, "and then?");
    }
    chain.at(6, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, said, "end_turn", 1000);
    world.mention("m5", "and now?");
    let mine = [thread.to_be_bytes().as_slice(), b"/sealed/"].concat();
    let before = held_under(chain, &mine);
    assert_eq!(before.len(), 8, "four messages and four answers are sealed");

    chain.at(7, 0);
    summarized(chain, "Ada set out the plan.");
    let after = held_under(chain, &mine);
    assert_eq!(thread_row(chain, thread).sealed, 1);
    assert_ne!(after[0], before[0]);
    assert_eq!(
        after[1..],
        before[1..],
        "the summary's block leaves the rest"
    );
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    assert_eq!(
        sent["messages"].as_array().unwrap().len(),
        3,
        "the summary, the answer after it and the new message: {sent}"
    );

    chain.at(8, 0);
    let said = json!([{ "type": "text", "text": "Now this." }]);
    model_says(chain, said, "end_turn");
    world.mention("m6", "go on");
    let later = held_under(chain, &mine);
    assert_eq!(thread_row(chain, thread).sealed, 3);
    assert_ne!(later[1], before[1]);
    assert_ne!(later[2], before[2]);
    assert_eq!(later[3..], before[3..]);

    let close = Op::Close { thread };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    assert_eq!(
        held_under(chain, &mine),
        later,
        "the close's block leaves them"
    );
    chain.at(10, 0);
    assert!(held_under(chain, &mine).is_empty());
    let exec = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    let rows = SEALED.scan(&exec, SEALED.prefix_of(&thread)).unwrap();
    assert!(rows.is_empty(), "a close leaves no row of a sealed part");
}

#[test]
fn a_part_sealed_over_one_kept_in_pieces_leaves_none_of_them() {
    let world = world();
    let thread = summarizing(&world);
    let chain = &world.chain;
    let mine = [thread.to_be_bytes().as_slice(), b"/sealed/"].concat();
    let before = held_under(chain, &mine);
    let (line, part) = &before[0];
    let host = chain.host(PROGRAM);
    let exec = host.exec(MockHost::env(PROGRAM));
    let piece = [line.as_slice(), b"/", &0u64.to_be_bytes()].concat();
    exec.blob_hold_on(*part, piece.clone()).unwrap();
    SEALED_PARTS.put(&exec, &(thread, 0), &vec![*part, *part]);
    assert_eq!(held_under(chain, &piece).len(), 1);

    chain.at(4, 0);
    summarized(chain, "Ada set out the plan.");
    assert!(held_under(chain, &piece).is_empty());
    let exec = host.exec(MockHost::env(PROGRAM));
    assert!(!SEALED_PARTS.has(&exec, &(thread, 0)));
}

fn sealed_too(chain: &MockChain, like: u64, thread: u64, parts: std::ops::Range<u64>) {
    let exec = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    let (_, like) = SEALED.scan(&exec, SEALED.prefix_of(&like)).unwrap()[0];
    for n in parts {
        let said = format!("part {n} of {thread}").into_bytes();
        let line = held_on(thread, &sealed_line(n));
        let part = exec
            .blob_put_on(HashKind::Sha256, crate::PART, said, line)
            .unwrap();
        SEALED.put(&exec, &(thread, n), &crate::Sealed { part, ..like });
    }
}

fn sealed_rows(chain: &MockChain) -> u64 {
    let exec = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    SEALED.all(&exec).unwrap().len() as u64
}

fn nothing_is_leaving(chain: &MockChain) {
    let exec = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    assert!(LEAVING.all(&exec).unwrap().is_empty());
    assert_eq!(BOOKED_FOR.get(&exec).unwrap(), None);
}

#[test]
fn closed_conversations_let_go_of_one_page_of_parts_a_block_between_them() {
    let world = world();
    let chain = &world.chain;
    let thread = summarizing(&world);
    let other = thread + 1_000;
    sealed_too(chain, thread, thread, 10..110);
    sealed_too(chain, thread, other, 0..20);
    let exec = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    LEAVING.put(&exec, &other, &Leaving::default());
    let sealed = sealed_rows(chain);
    assert!((LET_GO_A_BLOCK..LET_GO_A_BLOCK * 2).contains(&sealed));

    let close = Op::Close { thread };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    assert_eq!(sealed_rows(chain), sealed, "the close's block leaves them");
    chain.at(5, 0);
    assert_eq!(sealed_rows(chain), sealed - LET_GO_A_BLOCK);
    chain.at(6, 0);
    assert_eq!(sealed_rows(chain), 0);
    assert!(lines_of(chain, thread).is_empty());
    assert!(lines_of(chain, other).is_empty());
    nothing_is_leaving(chain);
}

#[test]
fn a_page_sent_by_hand_starts_no_second_run_a_block() {
    let world = world();
    let chain = &world.chain;
    let thread = summarizing(&world);
    sealed_too(chain, thread, thread, 10..210);
    let sealed = sealed_rows(chain);
    let close = Op::Close { thread };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    let page = Op::LetGoClosed;
    chain.submit(signed(BO), PROGRAM, &page).unwrap();
    assert_eq!(sealed_rows(chain), sealed - LET_GO_A_BLOCK);
    chain.at(5, 0);
    assert_eq!(sealed_rows(chain), sealed - LET_GO_A_BLOCK * 2);
    chain.at(6, 0);
    assert_eq!(sealed_rows(chain), sealed - LET_GO_A_BLOCK * 3);
    chain.at(7, 0);
    assert_eq!(sealed_rows(chain), 0);
    nothing_is_leaving(chain);
}

#[test]
fn the_next_close_books_again_a_page_whose_run_was_refused() {
    let world = world();
    let chain = &world.chain;
    let thread = summarizing(&world);
    let other = thread + 1_000;
    sealed_too(chain, thread, other, 0..20);
    let exec = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    LEAVING.put(&exec, &other, &Leaving::default());
    BOOKED_FOR.put(&exec, &3);
    let close = Op::Close { thread };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    chain.at(5, 0);
    assert_eq!(sealed_rows(chain), 0);
    nothing_is_leaving(chain);
}

// a picture of a screen as an earlier build kept it: its blob on a line of the conversation
#[allow(deprecated)]
fn of_a_screen(exec: &::program::ExecCtx, thread: u64, name: String) -> Picture {
    let blob = (exec.blob_put(HashKind::Sha256, crate::PART, name.clone().into_bytes())).unwrap();
    let line = crate::pictures::source_line(thread, &blob);
    exec.blob_hold_on(blob, line).unwrap();
    let source = PictureSource::Sealed {
        blob,
        len: 9,
        agent: 7,
        node: Vec::new(),
    };
    Picture { name, source }
}

fn called_and_pictured(chain: &MockChain, thread: u64, times: u64) {
    let exec = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    for n in 0..times {
        let call = format!("call_{n}");
        let line = crate::tools::held_for(thread, &call);
        let answer = format!("answer {n}").into_bytes();
        let answer = (exec.blob_put(HashKind::Sha256, crate::PART, answer)).unwrap();
        exec.blob_hold_on(answer, line).unwrap();
        CALL_POSITIONS.put(&exec, &(thread, call.clone()), &(1, 0));
        let picture = of_a_screen(&exec, thread, format!("screen {n}"));
        crate::pictures::added(&exec, thread, &call, picture).unwrap();
        let taken = crate::pictures::taken(&exec, thread, &call).unwrap();
        PICTURES.put(&exec, &(thread, 1_000 + n), &taken);
    }
}

#[test]
fn a_closed_conversations_calls_and_sealed_pictures_leave_by_the_page_too() {
    let world = world();
    let chain = &world.chain;
    let thread = summarizing(&world);
    let of_one_request = lines_of(chain, thread).len() as u64;
    called_and_pictured(chain, thread, 100);
    let mut held = lines_of(chain, thread).len() as u64;
    assert_eq!(held, of_one_request + 200);
    let close = Op::Close { thread };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    for height in 5..=8 {
        chain.at(height, 0);
        let now = lines_of(chain, thread).len() as u64;
        assert!(now < held);
        assert!(held - now <= LET_GO_A_BLOCK + of_one_request);
        held = now;
    }
    assert_eq!(held, 0);
    nothing_is_leaving(chain);
}

#[test]
fn a_dropped_calls_sealed_picture_is_held_no_more() {
    let world = world();
    let chain = &world.chain;
    let thread = summarizing(&world);
    let exec = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    let before = lines_of(chain, thread).len();
    let picture = of_a_screen(&exec, thread, "screen".to_owned());
    crate::pictures::added(&exec, thread, "call", picture).unwrap();
    assert_eq!(lines_of(chain, thread).len(), before + 1);
    crate::pictures::dropped(&exec, thread, "call").unwrap();
    assert_eq!(lines_of(chain, thread).len(), before);
}
