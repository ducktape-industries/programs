//! What is counted, and how: in time, as told, by silence, by an account's report; what is refused as
//! a promise nobody could count; and who may agree and end.
use super::*;

const PLACE: &str = "@acme/shop/order/1";

#[test]
fn a_proposal_is_counted_and_opens_no_work_and_an_owner_agrees_for_all() {
    let world = world();
    let promise = world.proposes(world.terms(sent_within(20)), None);
    world.orders(1..2, true);
    world.orders(2..4, false);
    assert_eq!(world.stands(promise), Stands::Proposed);
    assert_eq!(world.kept(promise), [true, false, false]);
    assert_eq!(world.promise(promise).task, None);
    assert_eq!(world.ends_with(&["1"]), Some(WaitEnd::Comes));

    let agree = Op::Agree { promise };
    let refused = world.submit(MAKER, &agree).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    world.agrees(promise);
    assert_eq!(
        world.stands(promise),
        Stands::Broken,
        "it was broken already"
    );
    assert_eq!(world.works(promise).owner, Some(world.ada));
    let agreed = world.promise(promise).agreed.unwrap();
    assert_eq!(agreed.by, world.owner);
    world.agrees(promise);
    assert_eq!(world.promise(promise).agreed, Some(agreed), "once");
}

#[test]
fn what_comes_in_time_is_kept_what_comes_late_is_not_and_what_is_called_off_is_neither() {
    let world = world();
    let promise = world.agreed(sent_within(20));
    world.order("1", "paid");
    world.order("1", "paid");
    world.passes(19);
    world.order("1", "sent");
    world.order("2", "paid");
    world.passes(5);
    world.order("2", "refunded");
    world.order("3", "sent");
    assert_eq!(world.kept(promise), [true]);

    world.order("4", "paid");
    world.passes(21);
    let late = world.counted(promise).pop().unwrap();
    assert_eq!(late, ("@acme/shop/order/4".into(), false, Came::NotYet));
    world.order("4", "sent");
    let (_, kept, came) = world.counted(promise).pop().unwrap();
    assert!(!kept, "late is late");
    assert!(matches!(came, Came::At(_)), "{came:?}");
    assert_eq!(world.kept(promise), [true, false]);
    assert_eq!(world.stands(promise), Stands::Kept);
}

#[test]
fn agreeing_starts_every_clock_anew() {
    let world = world();
    let promise = world.proposes(world.terms(sent_within(20)), None);
    world.order("1", "paid");
    world.passes(5);
    world.agrees(promise);
    world.passes(30);
    world.order("1", "sent");
    assert!(world.counted(promise).is_empty(), "it began before");
    world.orders(1..2, true);
    assert_eq!(world.kept(promise), [true], "the same address begins again");
}

#[test]
fn what_fails_counts_against_it_at_once_however_soon_it_came() {
    let world = world();
    let promise = world.agreed(sent_within(20));
    world.order("1", "paid");
    world.order("1", "lost");
    world.order("2", "lost");
    let counted = world.counted(promise);
    let [(address, false, Came::Failed(_))] = counted.as_slice() else {
        panic!("one that failed: {counted:?}");
    };
    assert_eq!(address, PLACE);
    assert!(world.waiting(promise).is_empty(), "nothing waits for it");
    world.order("3", "paid");
    world.passes(21);
    world.order("3", "lost");
    let (_, kept, came) = world.counted(promise).pop().unwrap();
    assert!(!kept && matches!(came, Came::Failed(_)), "{came:?}");
    assert_eq!(world.kept(promise), [false, false], "late or lost is one");
}

#[test]
fn what_closes_without_a_word_the_promise_names_is_called_off() {
    let world = world();
    let promise = world.agreed(sent_within(20));
    world.order("1", "paid");
    let closed = Says {
        tail: words(&["order", "1"]),
        kind: "forgotten".into(),
        closed: true,
    };
    world.chain.submit(signed(MAKER), SHOP, &closed).unwrap();
    world.passes(21);
    assert!(world.counted(promise).is_empty());
}

fn made_every_hour() -> Measure {
    Measure::InTime {
        at: format!("@{SHOP}/backup"),
        begins: words(&["made"]),
        kept: words(&["made"]),
        broken: words(&["failed"]),
        off: Vec::new(),
        seconds: 60 * 60,
    }
}

#[test]
fn one_that_has_to_come_again_is_waited_for_after_it_failed_too() {
    let world = world();
    let promise = world.agreed(made_every_hour());
    world.passes(50);
    world.says(&["backup"], "failed");
    world.passes(50);
    world.says(&["backup"], "made");
    assert_eq!(world.kept(promise), [false, true]);
    world.says(&["backup"], "failed");
    world.passes(61);
    let counted = world.counted(promise);
    let last: Vec<Came> = counted.into_iter().map(|one| one.2).skip(1).collect();
    assert!(
        matches!(last[..], [Came::Failed(_), Came::Never]),
        "{last:?}"
    );
}

#[test]
fn silence_breaks_what_has_to_come_again_and_again() {
    let world = world();
    let promise = world.agreed(made_every_hour());
    world.passes(50);
    world.says(&["backup"], "made");
    assert_eq!(world.kept(promise), [true], "its first clock ran at once");
    for _ in 0..2 {
        world.passes(61);
    }
    let came: Vec<Came> = world
        .counted(promise)
        .into_iter()
        .map(|one| one.2)
        .collect();
    assert!(matches!(came[..], [Came::At(_), Came::Never, Came::Never]));
    assert_eq!(world.stands(promise), Stands::Broken);
}

#[test]
fn each_check_says_by_itself_whether_it_passed() {
    let world = world();
    let promise = world.agreed(Measure::AsTold {
        at: format!("@{SHOP}/oven/*/check"),
        kept: words(&["passed"]),
        broken: words(&["failed"]),
    });
    world.says(&["oven", "2", "check"], "passed");
    world.says(&["oven", "3", "check"], "skipped");
    world.says(&["oven", "3"], "failed");
    world.says(&["oven", "3", "check"], "failed");
    assert_eq!(world.kept(promise), [true, false]);
}

#[test]
fn an_account_measures_what_no_program_announces_and_is_missed_when_it_says_nothing() {
    let world = world();
    let by = world.owner;
    let promise = world.agreed(Measure::Reported {
        by,
        seconds: Some(60 * 60),
    });
    let report = |kept| Op::Report {
        promise,
        kept,
        said: "Restored the copy".into(),
    };
    let refused = world.submit(MAKER, &report(true)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    world.submit(OWNER, &report(true)).unwrap();
    world.passes(50);
    world.submit(OWNER, &report(false)).unwrap();
    world.passes(0);
    assert_eq!(world.kept(promise), [true, false]);
    world.passes(61);
    assert_eq!(world.kept(promise), [true, false, false]);
    assert_eq!(world.stands(promise), Stands::Broken);
}

#[test]
fn what_nobody_could_count_or_take_up_is_no_promise() {
    let world = world();
    let refused = |change: &dyn Fn(&mut Terms)| {
        let mut terms = world.terms(sent_within(20));
        change(&mut terms);
        let propose = Op::Propose { terms, over: None };
        world.submit(MAKER, &propose).unwrap_err().code
    };
    let invalid: [&dyn Fn(&mut Terms); 6] = [
        &|terms| terms.words = " ".into(),
        &|terms| terms.share = Share { kept: 4, of: 3 },
        &|terms| terms.share = Share { kept: 0, of: 3 },
        &|terms| terms.takers.clear(),
        &|terms| terms.measure = sent_within(0),
        &|terms| terms.why = "x".repeat(TERMS_BYTES),
    ];
    for change in invalid {
        assert_eq!(refused(change), code::INVALID_INPUT);
    }
    let elsewhere = Measure::AsTold {
        at: "@acme/closed/order/*".into(),
        kept: words(&["sent"]),
        broken: words(&["lost"]),
    };
    let nowhere = refused(&|terms| terms.measure = elsewhere.clone());
    assert_eq!(nowhere, code::NOT_FOUND);
    assert_eq!(refused(&|terms| terms.takers = vec![99]), code::NOT_FOUND);
    let ada = world.ada;
    world.identity(MAKER, &identity::Op::Revoke { account: ada });
    assert_eq!(refused(&|_| ()), code::INVALID_INPUT, "Ada is revoked");
}

#[test]
fn whoever_proposed_takes_it_back_and_an_owner_ends_what_was_agreed() {
    let world = world();
    let proposal = world.proposes(world.terms(sent_within(20)), None);
    world.order("1", "paid");
    world.submit(MAKER, &Op::End { promise: proposal }).unwrap();
    world.passes(21);
    assert_eq!(world.stands(proposal), Stands::Ended);
    assert!(world.counted(proposal).is_empty());
    let again = world.submit(OWNER, &Op::Agree { promise: proposal });
    assert_eq!(again.unwrap_err().code, code::WRONG_STATE);

    let promise = world.agreed(sent_within(20));
    let end = Op::End { promise };
    let refused = world.submit(MAKER, &end).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    world.submit(OWNER, &end).unwrap();
    world.orders(2..3, true);
    assert!(world.counted(promise).is_empty());
    let page = PageRequest::first(10);
    let asked = Query::Ended { page };
    let Ok(Reply::Promises(ended)) = world.chain.query(PROGRAM, &asked) else {
        panic!("Ended answers promises");
    };
    let ended = ended.items.iter().map(|card| card.read().unwrap());
    let ended: Vec<PromiseId> = ended.map(|card| card.promise.id).collect();
    assert_eq!(ended, [promise, proposal]);
    let subscribers = subscriptions_contract::Query::Subscribers {
        address: "@acme/shop/order".into(),
        page: PageRequest::first(10),
    };
    let left = world.chain.query(subscriptions::PROGRAM, &subscribers);
    let Ok(subscriptions_contract::Reply::Subscribers(left)) = left else {
        panic!("Subscribers answers subscribers");
    };
    assert!(left.items.is_empty(), "nobody listens there any more");
}

#[test]
fn what_began_is_listed_with_the_time_it_has_to_be_kept_by() {
    let world = world();
    let promise = world.agreed(sent_within(20));
    world.order("1", "paid");
    let waiting = world.waiting(promise);
    let [case] = waiting.as_slice() else {
        panic!("one case");
    };
    assert_eq!((case.address.as_str(), case.late), (PLACE, None));
    assert_eq!(case.due, case.since + 20 * MINUTE);
}
