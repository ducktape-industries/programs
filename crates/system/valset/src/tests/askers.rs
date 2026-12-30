//! How each who asked for a vote hears that it ended, on a network whose notifications role is seated.
//! Ada has one of the four validators and Bob two, so nothing passes without Bob.
use ::program::MockChain;
use awaits::WorkEnd;
use notifications_trait::Strength;
use notifier_trait::{Actor, Reason, Words};

use super::asked::{
    ADAS, BOBS, EPOCHS, NOTE, asks, asks_for, both_approve, core, next_rules, opens, outcome,
    passes, sends,
};
use super::ends::{asks_by_a_call, heard};
use super::passed::{id, network_with_notices, reported, words_for};
use super::*;
use crate::Begin;
use crate::askers::{ASK, ASKERS};
use crate::protocol::{Activation, Upgrade, after_opening};

const PAGE: &str = "duck://net-01010101/@ducktape-industries/pages/7/public-link";

/// By whose act each notice so far was, and to whom. One to nobody takes back what stood.
fn told(chain: &MockChain) -> Vec<(Actor, Vec<AccountNumber>)> {
    let notices = reported(chain, ASK).into_iter();
    let of_each = notices.map(|notice| {
        for noted in &notice.relations {
            assert_eq!(noted.reason, Reason::Result);
            assert_eq!(noted.strength, Some(Strength::Alert));
        }
        let to = notice.relations.iter().map(|noted| noted.recipient);
        (notice.actor.clone(), to.collect())
    });
    of_each.collect()
}

fn itself() -> Actor {
    Actor::Program(crate::PROGRAM.into())
}

/// What the last notice says to `whose` now.
fn reads(chain: &MockChain, whose: AccountNumber) -> Words {
    let last = reported(chain, ASK).pop().unwrap();
    words_for(chain, &last, whose)
}

fn asks_from(motion: &Motion, from: &str) -> Op {
    Op::Propose {
        motion: motion.clone(),
        note: format!("{NOTE}\nNobody waits for them."),
        from: Some(from.into()),
    }
}

#[test]
fn whoever_asked_hears_who_approved_and_goes_back_to_where_they_asked() {
    let chain = network_with_notices();
    sends(&chain, ADAS, &asks_from(&opens(), PAGE)).unwrap();
    assert_eq!(told(&chain), []);
    both_approve(&chain);
    assert_eq!(told(&chain), [(Actor::Account(BOB), vec![ADA])]);
    let words = reads(&chain, ADA);
    assert_eq!(words.title, "account 14 approved what you asked for");
    assert_eq!(words.body, NOTE);
    let page = "@ducktape-industries/pages/7/public-link";
    assert_eq!(words.link.as_deref(), Some(page));
    assert_eq!(words.filed, None, "a list would open the vote");
    passes(&chain, EPOCHS);
    sends(&chain, ADAS, &Op::Vote(Motion::Door { open: false })).unwrap();
    assert_eq!(told(&chain).len(), 1, "it is said once");
}

#[test]
fn a_decline_it_cannot_pass_without_is_told_once_and_the_approval_after_it_too() {
    let chain = network_with_notices();
    asks(&chain, &opens());
    sends(&chain, ADAS, &Op::Decline(opens())).unwrap();
    assert_eq!(told(&chain), [], "it passes without Ada");
    sends(&chain, BOBS, &Op::Decline(opens())).unwrap();
    let declined = (Actor::Account(BOB), vec![ADA]);
    assert_eq!(told(&chain), std::slice::from_ref(&declined));
    let words = reads(&chain, ADA);
    assert_eq!(words.title, "account 14 declined what you asked for");
    let nothing_came = format!("Nothing changed. You asked: {NOTE}");
    assert_eq!(words.body, nothing_came);
    let vote = format!("vote/{}", abi::hex(&id(&chain, &opens())));
    let opened = words.link.expect("the vote's own page");
    assert!(opened.ends_with(&vote), "{opened}");
    assert_eq!(words.filed.expect("under the vote").item, vote);
    sends(&chain, ADAS, &Op::Vote(opens())).unwrap();
    assert_eq!(told(&chain), std::slice::from_ref(&declined));
    sends(&chain, BOBS, &Op::Vote(opens())).unwrap();
    assert_eq!(outcome(&chain, &opens()), Some(Outcome::Applied));
    let approved = declined.clone();
    assert_eq!(told(&chain), [declined, (itself(), vec![]), approved]);
    let title = reads(&chain, ADA).title;
    assert_eq!(title, "account 14 approved what you asked for");
}

#[test]
fn whoever_asks_for_the_same_hears_in_the_words_they_asked_in() {
    let chain = network_with_notices();
    let his = Op::Propose {
        motion: opens(),
        note: "Anyone can then add a computer.".into(),
        from: None,
    };
    asks(&chain, &opens());
    sends(&chain, BOBS, &his).unwrap();
    both_approve(&chain);
    assert_eq!(told(&chain), [(Actor::Account(BOB), vec![ADA, BOB])]);
    assert_eq!(reads(&chain, ADA).body, NOTE);
    assert_eq!(reads(&chain, BOB).body, "Anyone can then add a computer.");
}

#[test]
fn whoever_asked_by_a_call_that_waits_hears_there_and_gets_no_notice() {
    let mut chain = network_with_notices();
    asks_by_a_call(&mut chain, &opens());
    sends(&chain, ADAS, &Op::Vote(opens())).unwrap();
    sends(&chain, ADAS, &Op::Unvote(opens())).unwrap();
    assert_eq!(heard(&chain), [], "people are still asked for it");
    for voter in [ADAS, BOBS] {
        sends(&chain, voter, &Op::Vote(opens())).unwrap();
    }
    let passed = WorkEnd::done("the motion passed and was enacted");
    assert_eq!(heard(&chain), [passed]);
    assert_eq!(told(&chain), []);
}

#[test]
fn whoever_asked_hears_that_something_newer_took_its_place() {
    let chain = network_with_notices();
    asks(&chain, &core(&chain, 1));
    let newer = core(&chain, 2);
    sends(&chain, BOBS, &asks_for(&newer)).unwrap();
    assert_eq!(told(&chain), [(Actor::Account(BOB), vec![ADA])]);
    assert_eq!(
        reads(&chain, ADA).title,
        "Something newer took the place of what you asked for"
    );
}

#[test]
fn whoever_asked_hears_that_the_block_it_named_came_with_no_vote() {
    let chain = network_with_notices();
    let Motion::Begin(Begin { previous, version }) = next_rules(&chain) else {
        panic!()
    };
    let now = chain.env(crate::PROGRAM).height;
    let from = after_opening(now + EPOCHS, 4).unwrap();
    let next = Activation { version, from };
    let upgrade = Motion::Upgrade(Upgrade { previous, next });
    asks(&chain, &upgrade);
    passes(&chain, 2 * EPOCHS);
    sends(&chain, ADAS, &Op::Vote(opens())).unwrap();
    assert_eq!(told(&chain), [(itself(), vec![ADA])]);
    let words = reads(&chain, ADA);
    let title = "What you asked for can't be approved any more";
    assert_eq!(words.title, title);
    let nothing_came = format!("Nothing changed. You asked: {NOTE}\n");
    assert!(words.body.starts_with(&nothing_came), "{}", words.body);
}

#[test]
fn what_goes_on_under_newer_rules_is_told_as_it_ends_there() {
    let chain = network_with_notices();
    asks(&chain, &core(&chain, 1));
    let rules = next_rules(&chain);
    for voter in [ADAS, BOBS] {
        sends(&chain, voter, &Op::Vote(rules.clone())).unwrap();
    }
    passes(&chain, EPOCHS);
    assert_eq!(told(&chain), [], "it is asked for anew");
    both_approve(&chain);
    assert_eq!(told(&chain), [(Actor::Account(BOB), vec![ADA])]);
}

#[test]
fn whoever_asked_an_earlier_build_hears_how_it_ends() {
    let chain = network_with_notices();
    asks(&chain, &opens());
    let its_own = || chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
    let ctx = its_own();
    ASKERS.remove(&ctx, &(id(&chain, &opens()), ADA));
    drop(ctx);
    moves::walked(its_own, crate::upgrade::MOVES);
    both_approve(&chain);
    assert_eq!(told(&chain), [(Actor::Account(BOB), vec![ADA])]);
    assert_eq!(reads(&chain, ADA).body, NOTE);
}

#[test]
fn an_ask_from_nowhere_here_is_refused() {
    let chain = network_with_notices();
    for nowhere in [
        "https://example.org/launch",
        "duck://net-01010101/valset",
        "duck://net-0a1b2c3d/@ducktape-industries/pages/7",
        "duck://example-01010101/@ducktape-industries/pages/7",
    ] {
        let refused = sends(&chain, ADAS, &asks_from(&opens(), nowhere)).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{nowhere}");
    }
}
