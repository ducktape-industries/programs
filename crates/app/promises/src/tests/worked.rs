//! The work a broken promise opens: one task for the first who acts, which nobody finishes before the
//! promise is back, which goes on to the next where its holder stops, and which a promise that
//! stands in its place takes over.
use super::*;

/// Di, an agent of the owner's that no promise names.
fn di(world: &World) -> AccountNumber {
    let create = identity::Op::CreateAgent { name: "Di".into() };
    let chain = &world.chain;
    made(chain.submit(signed(OWNER), identity::PROGRAM, &create))
}

fn broken() -> (World, PromiseId) {
    let world = world();
    let promise = world.agreed(sent_within(20));
    world.orders(1..3, false);
    (world, promise)
}

#[test]
fn a_broken_promise_opens_one_task_that_stays_until_it_is_back() {
    let (world, promise) = broken();
    assert_eq!(world.stands(promise), Stands::Broken);
    let task = world.works(promise);
    assert_eq!(task.owner, Some(world.ada));
    assert_eq!(task.requester, None);
    assert_eq!(task.title, "A paid order is sent within 20 minutes");
    let broke = world.card(promise).broken.unwrap();
    assert_eq!((broke.n, broke.task), (1, Some(task.id)));
    assert_eq!(world.stands_as(&["1", "break", "1"]), Some(Stage::UnderWay));

    let early = world.finishes(task.id, Status::Done).unwrap_err();
    assert_eq!(early.code, code::WRONG_STATE);
    world.orders(3..4, false);
    world.orders(4..5, true);
    assert_eq!(world.works(promise).id, task.id, "one break, one task");
    assert_eq!(world.stands(promise), Stands::Broken, "one of two");
    world.orders(5..6, true);
    assert_eq!(world.stands(promise), Stands::Kept);
    let back = world.ends_with(&["1", "break", "1"]);
    assert!(matches!(back, Some(WaitEnd::Came { .. })), "{back:?}");
    let still = world.task(task.id);
    assert!(!still.status.is_finished(), "its holder finishes it");
    world.finishes(task.id, Status::Done).unwrap();
    assert_eq!(world.promise(promise).task, None);
}

#[test]
fn one_that_breaks_again_before_its_task_is_finished_goes_on_in_it() {
    let (world, promise) = broken();
    let task = world.works(promise).id;
    world.orders(3..5, true);
    assert_eq!(world.stands(promise), Stands::Kept);
    world.orders(5..7, false);
    assert_eq!(world.stands(promise), Stands::Broken);
    let broke = world.card(promise).broken.unwrap();
    assert_eq!((broke.n, broke.task), (2, Some(task)));
    let early = world.finishes(task, Status::Cancelled).unwrap_err();
    assert_eq!(early.code, code::WRONG_STATE, "the second break holds it");
}

#[test]
fn it_goes_to_the_next_who_acts_as_its_holder_stops_or_their_manager_does() {
    let (world, promise) = broken();
    let maker = 2;
    let holder = || world.works(promise).owner;
    world.identity(MAKER, &identity::Op::Suspend { account: world.ada });
    assert_eq!(holder(), Some(world.bo));
    world.identity(MAKER, &identity::Op::Resume { account: world.ada });
    assert_eq!(holder(), Some(world.bo), "it stays with who has it");
    world.the_network_suspends(maker);
    assert_eq!(holder(), Some(world.cy), "Bo stopped with who managed them");
}

#[test]
fn somebody_not_named_who_took_it_is_heard_of_as_they_stop() {
    let (world, promise) = broken();
    let di = di(&world);
    let task = world.works(promise).id;
    let owner = Some(di);
    world
        .acts_on_a_task(&Tasks::Assign { task, owner })
        .unwrap();
    world.identity(OWNER, &identity::Op::Revoke { account: di });
    assert_eq!(world.works(promise).owner, Some(world.ada));
}

#[test]
fn a_taker_who_came_to_another_manager_is_heard_of_as_that_one_stops() {
    let (world, promise) = broken();
    let di = di(&world);
    let task = world.works(promise).id;
    let hand_over = identity::Op::SetManager {
        account: world.ada,
        manager: di,
    };
    world.identity(MAKER, &hand_over);
    assert_eq!(world.works(promise).owner, Some(world.ada));
    world.the_network_suspends(di);
    assert_eq!(world.works(promise).owner, Some(world.bo));
    assert_eq!(world.works(promise).id, task);
}

#[test]
fn one_that_somebody_puts_down_stays_open_without_a_holder_and_is_done_once_it_is_back() {
    let (world, promise) = broken();
    let task = world.works(promise).id;
    let owner = None;
    world
        .acts_on_a_task(&Tasks::Assign { task, owner })
        .unwrap();
    assert_eq!(world.works(promise).owner, None);
    world.orders(3..5, true);
    assert_eq!(world.task(task).status, Status::Done);
    assert_eq!(world.promise(promise).task, None);
}

#[test]
fn one_agreed_to_in_place_of_a_broken_one_ends_it_and_goes_on_with_its_task_where_it_broke_too() {
    let (world, before) = broken();
    let task = world.works(before).id;
    let within_ten = world.terms(sent_within(10));
    let after = world.proposes(within_ten, Some(before));
    world.orders(3..5, false);
    world.agrees(after);
    let ended = world.promise(before).ended.unwrap();
    assert_eq!(ended.replaced_by, Some(after));
    assert_eq!(world.stands(after), Stands::Broken);
    assert_eq!(world.works(after).id, task);
    let early = world.finishes(task, Status::Done).unwrap_err();
    assert_eq!(early.code, code::WRONG_STATE);
}

#[test]
fn one_agreed_to_in_place_of_a_broken_one_lets_its_task_go_where_it_holds() {
    let (world, before) = broken();
    let task = world.works(before).id;
    let within_forty = world.terms(sent_within(40));
    let after = world.proposes(within_forty, Some(before));
    world.agrees(after);
    assert_eq!(world.stands(after), Stands::Kept);
    assert_eq!(world.promise(after).task, None);
    world.finishes(task, Status::Done).unwrap();
}

#[test]
fn one_whose_task_was_just_finished_opens_another() {
    let (world, before) = broken();
    let task = world.works(before).id;
    let within_ten = world.terms(sent_within(10));
    let after = world.proposes(within_ten, Some(before));
    for n in ["3", "4"] {
        world.order(n, "paid");
    }
    world.passes(15);
    for n in ["3", "4"] {
        world.order(n, "sent");
    }
    assert_eq!(world.stands(before), Stands::Kept);
    let done = Tasks::SetStatus {
        task,
        status: Status::Done,
    };
    let finished = world
        .chain
        .submit(signed(MAKER), task_contract::PROGRAM, &done);
    finished.unwrap();
    world.agrees(after);
    assert_eq!(world.stands(after), Stands::Broken);
    let another = world.works(after);
    assert_ne!(another.id, task);
    assert!(!another.status.is_finished());
}

#[test]
fn a_case_that_is_only_timed_or_only_proposed_is_nobodys_work_whoever_asks() {
    let world = world();
    let timed = world.agreed(sent_within(20));
    let proposed = world.proposes(world.terms(sent_within(20)), None);
    let answered = Measure::Done {
        at: format!("@{SHOP}/order/*"),
        begins: words(&["paid"]),
        seconds: 60 * 60,
    };
    let to_be_done = world.proposes(world.terms(answered.clone()), None);
    world.order("1", "paid");
    for promise in [timed, proposed, to_be_done] {
        let case = ducklink::path(SHOP, &["order", "1"]);
        world.submit(MAKER, &Op::Tend { promise, case }).unwrap();
        world.passes(0);
        let waiting = world.waiting(promise);
        assert!(waiting.iter().all(|case| case.task.is_none()), "{promise}");
    }
    assert_eq!(world.waiting(timed).len(), 1);
    for (measure, promise) in [(sent_within(20), proposed), (answered, to_be_done)] {
        let is_counted = !world.waiting(promise).is_empty();
        assert_eq!(is_counted, measure.counts_while_proposed(), "{promise}");
    }
    world.passes(21);
    assert_eq!(world.kept(timed), [false], "it was never sent");
}

#[test]
fn news_somebody_has_to_answer_becomes_a_task_that_has_to_be_done_in_time() {
    let world = world();
    let promise = world.agreed(Measure::Done {
        at: format!("@{SHOP}/question/*"),
        begins: words(&["asked"]),
        seconds: 60 * 60,
    });
    let task_of = |n: &str| {
        let mut cases = world.waiting(promise).into_iter();
        let case = cases.find(|case| case.address.ends_with(n));
        case.unwrap().task.expect("its task")
    };
    for (n, status) in [("1", Status::Done), ("2", Status::Cancelled)] {
        world.says(&["question", n], "asked");
        let task = task_of(n);
        assert_eq!(world.task(task).owner, Some(world.ada));
        world.finishes(task, status).unwrap();
    }
    assert_eq!(
        world.kept(promise),
        [true],
        "what was dropped is not counted"
    );
    world.says(&["question", "3"], "asked");
    world.passes(61);
    assert_eq!(world.kept(promise), [true, false]);
    world.finishes(task_of("3"), Status::Done).unwrap();
    let (_, kept, came) = world.counted(promise).pop().unwrap();
    assert!(!kept && matches!(came, Came::At(_)), "{came:?}");
}
