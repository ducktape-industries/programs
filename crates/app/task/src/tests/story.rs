//! What people read of a task's way: its NOW lines, kept as each is written and found again after an
//! upgrade over steps kept before.
use super::*;
use store::said::LinkSaid;

fn says(host: &MockHost, task: TaskId, now: &str) {
    let now = now.to_owned();
    send(host, TECH, Op::SetNow { task, now }).unwrap();
}

fn said_of(host: &MockHost, tail: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut after = None;
    loop {
        let ask_for = LinkSaid {
            path: vec![tail.to_owned()],
            page: PageRequest::resume(after, 1),
        };
        let page = match ask(host, Query::LinkSaid(ask_for)) {
            Reply::LinkSaid(said) => said,
            other => panic!("{other:?}"),
        };
        found.extend(page.items.into_iter().map(|line| {
            let line = line.read().unwrap();
            format!("{} {} {}", line.seq, line.by, line.text)
        }));
        after = page.next;
        if after.is_none() {
            return found;
        }
    }
}

fn walk_again(host: &MockHost) {
    let answers = Box::new(attribution_answers);
    let seat = attribution::PROGRAM.into();
    host.borrow_mut().siblings.insert(seat, answers);
    moves::walked(|| host.exec(env()), crate::upgrade::MOVES);
}

#[test]
fn what_was_said_of_a_task_is_read_newest_first_without_the_steps_between() {
    let host = host_numbered_from(1104);
    open(&host, "a").unwrap();
    let note = Op::Note {
        task: 1104,
        text: "a note".into(),
    };
    send(&host, TECH, note).unwrap();
    says(&host, 1104, "building it");
    says(&host, 1104, "");
    says(&host, 1104, "it is live");
    let story = [
        "6 21 it is live",
        "4 21 building it",
        "1 15 reading the spec",
    ];
    assert_eq!(said_of(&host, "1104"), story);
    assert!(said_of(&host, "1105").is_empty(), "no such task");
    assert!(said_of(&host, "general").is_empty(), "no task's number");

    let ctx = host.exec(env());
    for kept in state::NOWS.all(&ctx).unwrap() {
        state::NOWS.remove(&ctx, &kept);
    }
    assert!(said_of(&host, "1104").is_empty());
    walk_again(&host);
    assert_eq!(said_of(&host, "1104"), story);
}
