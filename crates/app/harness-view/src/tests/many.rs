//! A day of many conversations: it is read a block of them at a time, what one block brings waits for
//! the rest, and a thing that changes hands sends the few asked beside it.
use super::work::{at_a_task, by_work, spent_in};
use super::*;
use program::implements::Called;

fn of_many() -> Net {
    let mut net = Net {
        runs_task: true,
        ..Net::default()
    };
    for conversation in 300..400 {
        net.threads.push(at_a_task(conversation, SCOUT));
        net.usage.push(spent_in(SCOUT, conversation));
    }
    net
}

fn is_from<const FIRST: u64>(query: &harness::Query) -> bool {
    match query {
        harness::Query::OpenedAt { conversations, .. } => {
            conversations.iter().any(|one| *one >= FIRST)
        }
        _ => false,
    }
}

fn tasks_of(query: ::task::Query) -> Option<Vec<String>> {
    match query {
        ::task::Query::LinkStandings(ask) => Some(ask.paths.concat()),
        _ => None,
    }
}

fn asked_of_tasks(cx: &TestAppContext) -> Vec<Vec<String>> {
    let asked = cx.host().requests::<NamedQuery>().into_iter();
    let of_tasks = asked.filter(|call| call.target == ::task::PROGRAM);
    let its_own = of_tasks.filter(|call| Called::read(&call.body).is_none());
    let questions = its_own.map(|call| abi::decode(&call.body).expect("a task query"));
    questions.filter_map(tasks_of).collect()
}

fn tells_what_finished(cx: &TestAppContext) -> bool {
    cx.find("work-finished").is_some()
}

#[test]
fn a_day_of_many_asks_how_each_thing_stands_once_all_of_it_is_read() {
    let mut net = of_many();
    net.holds = Some(is_from::<320>);
    let (mut cx, net) = seated_wearing(net, EDDY, by_work);
    presses(&mut cx, &["agent-12"]);
    let later: [fn(&harness::Query) -> bool; 3] = [is_from::<340>, is_from::<360>, is_from::<380>];
    for held in later {
        net.borrow_mut().holds = Some(held);
        answer_held(&cx.host());
        cx.run_until_parked();
        let asked = asked_of_tasks(&cx);
        assert!(asked.is_empty(), "{asked:?}");
        assert!(!tells_what_finished(&cx), "{:?}", cx.texts());
    }
    net.borrow_mut().holds = None;
    answer_held(&cx.host());
    cx.run_until_parked();
    let asked = asked_of_tasks(&cx);
    let sizes: Vec<usize> = asked.iter().map(Vec::len).collect();
    // The blocks' tasks by twenty, then the five rows the page draws, which its record asks about.
    assert_eq!(sizes, [20, 20, 20, 20, 20, 5]);
    let tasks: BTreeSet<String> = asked.into_iter().flatten().collect();
    assert_eq!(tasks, (300..400).map(|task| task.to_string()).collect());
    assert!(tells_what_finished(&cx), "{:?}", cx.texts());
}

#[test]
fn a_task_that_changes_hands_sends_the_twenty_asked_with_it() {
    let (mut cx, net) = seated_wearing(of_many(), EDDY, by_work);
    presses(&mut cx, &["agent-12"]);
    let asked = asked_of_tasks(&cx).len();
    net.borrow_mut().owed =
        |program, number| ((program, number) == (::task::PROGRAM, "350")).then_some(EDDY);
    let sent = cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
    let sent: Vec<Vec<String>> = sent.into_iter().filter_map(tasks_of).collect();
    let sizes: Vec<usize> = sent.iter().map(Vec::len).collect();
    assert_eq!(sizes, [20], "{sent:?}");
    // The record asks anew about the rows the page draws, the task now waiting on the reader among
    // them.
    let anew = asked_of_tasks(&cx).split_off(asked);
    let [rows] = &anew[..] else {
        panic!("{anew:?}")
    };
    assert!(rows.len() < 20 && rows.contains(&"350".into()), "{rows:?}");
    assert!(cx.find("work-yours").is_some(), "{:?}", cx.texts());
}
