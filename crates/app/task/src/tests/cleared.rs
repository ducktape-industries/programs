//! What a task asks an account and what it only keeps still for: a hold stands on nobody's list and ends as they
//! speak, and a question cleared off a list is over, is told once as no answer, and is never asked there again.
use super::recommended::{answer, asking, recommend, waiting_on, words_told};
use super::*;
use ::program::code;

fn hold(host: &MockHost, by: u64, id: TaskId, link: &str) -> Result<(), Error> {
    let op = Op::Hold {
        task: id,
        link: link.into(),
        until: ORTHORY,
    };
    send(host, by, op)
}

fn clear(host: &MockHost, by: u64, id: TaskId, asked: u64) -> Result<(), Error> {
    let op = Op::Clear {
        task: id,
        link: MESSAGE.into(),
        account: ORTHORY,
        asked,
    };
    send(host, by, op)
}

/// The height every op of these hosts runs at.
const ASKED: u64 = 77;

fn holds(host: &MockHost, id: TaskId) -> Vec<(String, u64)> {
    let asked = Query::Holds {
        tasks: vec![id],
        page: page(),
    };
    let Reply::Holds(listed) = ask(host, asked) else {
        panic!("holds");
    };
    let read = |(_, held): (TaskId, abi::open::Open<Held>)| {
        let held = held.read().unwrap();
        (held.link, held.until)
    };
    listed.items.into_iter().map(read).collect()
}

fn is_listed(host: &MockHost) -> bool {
    let awaiting = Query::AwaitedBy {
        account: ORTHORY,
        page: page(),
    };
    let is_awaited = !ids(ask(host, awaiting)).is_empty();
    assert_eq!(!waiting_on(host, ORTHORY).is_empty(), is_awaited);
    is_awaited
}

fn dealt(host: &MockHost, id: TaskId) -> Option<Dealt> {
    steps(host, id).iter().rev().find_map(|what| match what {
        What::Happened { happened, .. } => Dealt::of(happened),
        _ => None,
    })
}

fn asked_in_answer(host: &MockHost) -> Option<String> {
    abi::decode(&host.take_output()).unwrap()
}

#[test]
fn a_hold_stands_on_no_list_and_their_next_word_there_wakes_the_owner() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    hold(&host, TECH, id, MESSAGE).unwrap();
    assert_eq!(task(&host, id).status, Status::Waiting);
    assert_eq!(holds(&host, id), [(MESSAGE.to_owned(), ORTHORY)]);
    assert_eq!(dealt(&host, id), Some(Dealt::Held(ORTHORY)));
    assert!(!is_listed(&host));
    let steps = task(&host, id).steps;
    hold(&host, TECH, id, MESSAGE).unwrap();
    assert_eq!(task(&host, id).steps, steps, "it holds so already");

    host.take_emitted();
    announce(&host, posted(general(), Some(3), 18)).unwrap();
    assert!(quiet(&host), "someone else's word ends no hold");
    announce(&host, posted(general(), Some(3), ORTHORY)).unwrap();
    assert_eq!(woke(&host).0, [TECH]);
    assert_eq!(holds(&host, id), []);
    assert_eq!(task(&host, id).status, Status::Active);
}

#[test]
fn a_hold_takes_the_place_of_a_question_there_and_leaves_every_other_wait() {
    let (host, id) = asking(MESSAGE);
    recommend(&host, TECH, (id, MESSAGE), Some(answer("Yes"))).unwrap();
    await_also(&host, id, CHANGE, None);
    assert!(is_listed(&host));
    hold(&host, TECH, id, MESSAGE).unwrap();
    assert!(!is_listed(&host));
    assert_eq!(words_told(&host, id), []);
    let standing = |link: &str| (link.to_owned(), WaitState::Waiting);
    assert_eq!(waited_on(&host, id), [standing(MESSAGE), standing(CHANGE)]);
    let refused = recommend(&host, TECH, (id, MESSAGE), Some(answer("Yes")));
    assert_eq!(refused.unwrap_err().code, code::WRONG_STATE);

    await_also(&host, id, MESSAGE, Some(ORTHORY));
    assert!(is_listed(&host), "asked something there after all");
    assert_eq!(holds(&host, id), []);
}

#[test]
fn whoever_awaits_a_person_is_answered_that_they_are_asked_and_an_agent_or_a_change_is_not() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    let mut said = Vec::new();
    for (link, awaited) in [
        (MESSAGE, Some(ORTHORY)),
        (CHANGE, Some(REVIEWER)),
        (CHANGE, None),
    ] {
        host.take_output();
        await_on(&host, id, link, awaited).unwrap();
        said.push(asked_in_answer(&host));
    }
    let [Some(asked), None, None] = said.as_slice() else {
        panic!("a person alone is asked: {said:?}");
    };
    assert!(asked.contains("hold"), "{asked}");
}

#[test]
fn a_cleared_question_is_gone_told_once_as_no_yes_and_never_asked_there_again() {
    let (host, id) = asking(MESSAGE);
    recommend(&host, TECH, (id, MESSAGE), Some(answer("Yes"))).unwrap();
    host.take_emitted();
    clear(&host, ORTHORY, id, ASKED).unwrap();
    assert!(!is_listed(&host), "gone before the owner is told");
    assert_eq!(words_told(&host, id), []);
    assert_eq!(dealt(&host, id), Some(Dealt::Cleared(ORTHORY)));
    let told: Vec<String> = (told_the_talks(&host).into_iter().filter_map(noticed))
        .filter_map(|(_, words)| words)
        .collect();
    let [told] = told.as_slice() else {
        panic!("its owner is told once: {told:?}");
    };
    assert!(told.starts_with(&format!("<@{TECH}>")), "{told}");
    assert!(told.contains("That is no yes"), "{told}");
    assert_eq!(waited_on(&host, id), []);
    assert_eq!(task(&host, id).status, Status::Active);

    let refused = await_on(&host, id, MESSAGE, Some(ORTHORY)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let also = Op::AwaitAlso {
        task: id,
        link: MESSAGE.into(),
        awaited: Some(ORTHORY),
    };
    assert!(send(&host, REVIEWER, also).is_err());
    assert!(!is_listed(&host));
    let steps = task(&host, id).steps;
    clear(&host, ORTHORY, id, ASKED).unwrap();
    assert_eq!(task(&host, id).steps, steps, "cleared already");

    await_on(&host, id, MESSAGE, Some(18)).unwrap();
    await_on(&host, id, NEXT_MESSAGE, Some(ORTHORY)).unwrap();
    assert!(is_listed(&host), "a new question is asked");
    hold(&host, TECH, id, MESSAGE).unwrap();
}

#[test]
fn a_question_stays_off_the_list_when_its_owner_could_not_be_told_it_was_cleared() {
    let (host, id) = asking(MESSAGE);
    suspends_the_owner(&host);
    clear(&host, ORTHORY, id, ASKED).unwrap();
    assert_eq!(wait_state(&host, id), Some(WaitState::Unwoken));
    assert!(!is_listed(&host));
}

#[test]
fn an_owner_that_clears_for_someone_goes_on_at_once_and_is_told_nothing() {
    let (host, id) = asking(MESSAGE);
    host.take_emitted();
    clear(&host, TECH, id, ASKED).unwrap();
    assert!(woke(&host).0.is_empty());
    assert_eq!(waited_on(&host, id), []);
    assert_eq!(task(&host, id).status, Status::Active);
}

#[test]
fn what_nobody_read_or_nobody_asked_is_not_cleared() {
    let (host, id) = asking(MESSAGE);
    let unread = clear(&host, ORTHORY, id, ASKED - 1).unwrap_err();
    assert_eq!(unread.code, code::STALE);
    assert!(is_listed(&host));
    hold(&host, TECH, id, MESSAGE).unwrap();
    let unasked = clear(&host, ORTHORY, id, ASKED).unwrap_err();
    assert_eq!(unasked.code, code::WRONG_STATE);
    assert_eq!(holds(&host, id), [(MESSAGE.to_owned(), ORTHORY)]);
}

#[test]
fn a_question_carries_the_press_that_clears_it_wherever_it_is_listed() {
    let (host, id) = asking(MESSAGE);
    let own = rows(&host, ORTHORY, "own").remove(0);
    for row in [waiting_on(&host, ORTHORY).remove(0), own] {
        let clears = row.clears.0.expect("a press that clears it");
        assert_eq!(clears.leaves_it, notifier_trait::Unanswered::Cleared);
        let op = Op::Clear {
            task: id,
            link: MESSAGE.into(),
            account: ORTHORY,
            asked: ASKED,
        };
        assert_eq!(abi::decode::<Op>(&clears.op).unwrap(), op);
    }
}
