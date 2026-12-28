//! The two lines: what was agreed is counted whatever waits among the proposals, and one that cannot
//! be counted is passed over, so what came after it is counted all the same.
use super::*;

/// Breaks the terms a promise is kept with, as no op could.
fn spoils(world: &World, promise: PromiseId) {
    let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    let mut spoiled = PROMISES.get(&ctx, &promise).unwrap().unwrap();
    if let Measure::InTime { at, .. } = &mut spoiled.terms.measure {
        *at = "no address".into();
    }
    PROMISES.put(&ctx, &promise, &spoiled);
}

#[test]
fn one_that_cannot_be_counted_is_passed_over_and_says_so_and_the_others_are_counted() {
    let world = world();
    let first = world.agreed(sent_within(20));
    let spoiled = world.agreed(sent_within(20));
    let last = world.agreed(sent_within(20));
    spoils(&world, spoiled);
    world.orders(1..3, true);
    assert_eq!(world.kept(first), [true, true]);
    assert_eq!(world.kept(last), [true, true]);
    let passed_over = world.promise(spoiled).passed_over.unwrap();
    assert_eq!(passed_over.times, 4, "paid and sent, twice");
    assert!(passed_over.why.contains("no address"));
    assert_eq!(world.promise(first).passed_over, None);
}

#[test]
fn what_was_agreed_is_counted_while_many_proposals_still_wait() {
    let world = world();
    let agreed = world.agreed(sent_within(20));
    for _ in 0..60 {
        world.proposes(world.terms(sent_within(20)), None);
    }
    let says = Says {
        tail: words(&["order", "1"]),
        kind: "paid".into(),
        closed: false,
    };
    world.chain.submit(signed(MAKER), SHOP, &says).unwrap();
    let env = world.chain.env(PROGRAM);
    world.chain.at(env.height + 2, env.time);
    let page = PageRequest::first(100);
    let begun = |promise| {
        let page = page.clone();
        let asked = Query::Waiting { promise, page };
        match world.chain.query(PROGRAM, &asked) {
            Ok(Reply::Waiting(waiting)) => waiting.items.len(),
            other => panic!("Waiting answers cases: {other:?}"),
        }
    };
    assert_eq!(begun(agreed), 1);
    assert_eq!(begun(agreed + 60), 0, "the last proposal waits its turn");
    world.passes(0);
    assert_eq!(begun(agreed + 60), 1);
}

#[test]
fn only_the_scheduler_says_a_count_was_refused_and_only_the_role_what_was_announced() {
    let world = world();
    let refused = scheduler_contract::RunRefused {
        entry: 1,
        refusal: abi::Refusal::new("invalid_input", "no"),
    };
    let refused = Op::CountRefused {
        which: Which::Agreed,
        refused,
    };
    let by_an_account = world.submit(OWNER, &refused).unwrap_err();
    assert_eq!(by_an_account.code, code::UNAUTHORIZED);
    let announced = subscriptions_contract::Announcement {
        n: 1,
        addresses: vec!["@acme/shop/order/1".into()],
        kind: "sent".into(),
        by: None,
        height: 1,
        text: String::new(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    };
    let announced = world.submit(OWNER, &Op::Announced(announced)).unwrap_err();
    assert_eq!(announced.code, code::UNAUTHORIZED);
}
