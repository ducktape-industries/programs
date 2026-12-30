//! What a vote that passed left out, and who is told of it.
use ::program::{ExecCtx, MockChain, QueryCtx};
use notifications_trait::{Report, Strength};
use notifier_trait::{Reason, Words};
use store::Map;
use store::labels::LinkPreviews;
use store::standings::{LinkStandings, Stage};

use super::asked::{ADAS, BOBS, asks, both_approve, network_of, outcome, roles, sends};
use super::notices::{FEED, asks_words};
use super::together::{APP, MOVED, grant, seats_programs, sets};
use super::*;
use crate::askers::ASK;
use crate::passed::RESULT;
use crate::{Done, OBJECT, Passed};

const HEARD: Map<u64, Report> = Map::new("heard/");

/// Fills the notifications role: keeps every report, in the order they came.
struct Feed;

impl Program for Feed {
    const NAME: &'static str = FEED;
    type Op = ();
    type Query = ();
    type Reply = Vec<Report>;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Feed: notifications_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Report>, Error> {
        Ok(HEARD
            .all(ctx)?
            .into_iter()
            .map(|(_, report)| report)
            .collect())
    }
}

impl notifications_trait::Notifications for Feed {
    fn report(ctx: &ExecCtx, reports: Vec<notifications_trait::Report>) -> Result<(), Error> {
        for report in reports {
            let next = HEARD.all(ctx)?.len() as u64;
            HEARD.put(ctx, &next, &report);
        }
        Ok(())
    }

    notifications_trait::tells_no_one!();
}

pub(super) fn network_with_notices() -> MockChain {
    let roles = MockHost::roles_and(roles(), notifications_trait::NAME, FEED);
    let mut chain = seats_programs(network_of(roles));
    chain.seat::<Feed>(FEED);
    chain
}

pub(super) fn reported(chain: &MockChain, kind: &str) -> Vec<Report> {
    let reports: Vec<Report> = chain.query(FEED, &()).unwrap();
    let of_this_kind = reports.into_iter();
    of_this_kind
        .filter(|report| report.object.kind() == kind)
        .collect()
}

fn results(chain: &MockChain) -> Vec<Report> {
    reported(chain, RESULT)
}

fn words(chain: &MockChain, report: &Report) -> Words {
    words_for(chain, report, BOB)
}

pub(super) fn words_for(chain: &MockChain, report: &Report, recipient: AccountNumber) -> Words {
    let asked = Env {
        origin: Origin::Program(FEED.into()),
        ..chain.env(crate::PROGRAM)
    };
    let host = chain.host(crate::PROGRAM);
    match Valset::query(&host.query(asked), asks_words(report, recipient)).unwrap() {
        Reply::Words(Some(words)) => *words,
        other => panic!("{other:?}"),
    }
}

fn passed(chain: &MockChain, motion: &Motion) -> Option<Passed> {
    let vote = id(chain, motion);
    match chain
        .query(crate::PROGRAM, &Query::Passed { vote })
        .unwrap()
    {
        Reply::Passed(passed) => passed.map(|passed| *passed),
        other => panic!("{other:?}"),
    }
}

fn all_passed(chain: &MockChain) -> Vec<Option<Motion>> {
    let page = PageRequest::default();
    match chain
        .query(crate::PROGRAM, &Query::AllPassed { page })
        .unwrap()
    {
        Reply::AllPassed(page) => {
            let votes = whole::votes(&whole::on_the(chain), WhichVotes::Passed).1;
            let as_passed = votes.iter().map(|vote| vote.as_passed().unwrap());
            assert_eq!(as_passed.collect::<Vec<_>>(), page.items);
            let passed = page.items.iter();
            passed.map(|passed| passed.motion.read()).collect()
        }
        other => panic!("{other:?}"),
    }
}

pub(super) fn id(chain: &MockChain, motion: &Motion) -> Vec<u8> {
    let host = chain.host(crate::PROGRAM);
    let asked = host.query(chain.env(crate::PROGRAM));
    crate::rules::named(&asked, motion)
}

/// The label of the vote's link and the word it stands under.
pub(super) fn link(chain: &MockChain, motion: &Motion) -> (Option<String>, String) {
    let paths = vec![vec![OBJECT.to_owned(), abi::hex(&id(chain, motion))]];
    let page = PageRequest::default();
    let labels = Query::LinkPreviews(LinkPreviews {
        paths: paths.clone(),
        page: page.clone(),
    });
    let Ok(Reply::LinkPreviews(mut labels)) = chain.query(crate::PROGRAM, &labels) else {
        panic!()
    };
    let standings = Query::LinkStandings(LinkStandings { paths, page });
    let Ok(Reply::LinkStandings(mut standings)) = chain.query(crate::PROGRAM, &standings) else {
        panic!()
    };
    let standing = standings.items.remove(0).1;
    match standing.map(|standing| standing.stage) {
        Some(Stage::Over { word, .. }) => (labels.items.remove(0).1, word),
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_a_vote_left_out_is_told_to_who_asked_and_who_votes() {
    let chain = network_with_notices();
    let all = Motion::Together(vec![sets(&chain, &[APP, MOVED]), grant("two", &[MOVED])]);
    assert_eq!(passed(&chain, &all), None);
    asks(&chain, &all);
    both_approve(&chain);

    let kept = passed(&chain, &all).unwrap();
    assert_eq!(kept.motion.read(), Some(all.clone()));
    assert_eq!(kept.asked_by, Some(ADA));
    assert_eq!(kept.left_out, [MOVED]);
    assert_eq!(Some(kept.decision.outcome), outcome(&chain, &all));

    let results = results(&chain);
    let [result] = results.as_slice() else {
        panic!("{results:?}")
    };
    let mut told = Vec::new();
    for noted in &result.relations {
        assert_eq!(noted.reason, Reason::Result);
        assert_eq!(noted.strength, Some(Strength::Alert));
        told.push(noted.recipient);
    }
    assert_eq!(told, [ADA, BOB]);
    assert!(reported(&chain, ASK).is_empty(), "nobody is told twice");
    let words = words(&chain, result);
    assert_eq!(words.title, "Approved, but part of it was left out");
    assert_eq!(
        words.body,
        "It did not change a setting of the halo program: it goes with the change of acme/moved, which was left out. The change of the program acme/moved was left out."
    );
    let opens = words.link.expect("the vote's own page");
    assert!(opens.ends_with(&abi::hex(&id(&chain, &all))), "{opens}");
    assert!(!words.waits);
    let (label, word) = link(&chain, &all);
    assert!(label.is_some());
    assert_eq!(word, "Approved in part");
}

#[test]
fn a_vote_whose_op_its_program_cannot_read_is_told_as_one_nothing_came_of() {
    let chain = network_with_notices();
    let unread = Motion::Role {
        role: abi::role::HALO.into(),
        op: vec![0xff],
    };
    for voter in [ADAS, BOBS] {
        sends(&chain, voter, &Op::Vote(unread.clone())).unwrap();
    }
    let results = results(&chain);
    assert_eq!(results.len(), 1);
    let words = words(&chain, &results[0]);
    let title = "Approved, but nothing of it was carried out";
    assert_eq!(words.title, title);
    let begins = "It did not change a setting of the halo program: ";
    assert!(words.body.starts_with(begins), "{}", words.body);
    assert_eq!(link(&chain, &unread).1, "Nothing done");
}

#[test]
fn a_vote_each_change_of_which_was_left_out_is_told_as_one_nothing_came_of() {
    for alone in [false, true] {
        let chain = network_with_notices();
        let part = sets(&chain, &[MOVED]);
        let motion = match alone {
            true => part.motion(),
            false => Motion::Together(vec![part]),
        };
        asks(&chain, &motion);
        both_approve(&chain);
        let kept = passed(&chain, &motion).unwrap();
        assert!(!kept.decision.outcome.is_refused(), "programs took the op");
        assert_eq!(kept.left_out, [MOVED]);
        assert_eq!(kept.done(), Done::Nothing);
        let results = results(&chain);
        assert_eq!(results.len(), 1);
        let words = words(&chain, &results[0]);
        assert_eq!(words.title, "Approved, but nothing of it was carried out");
        assert_eq!(
            words.body,
            "The change of the program acme/moved was left out."
        );
        assert_eq!(link(&chain, &motion).1, "Nothing done");
    }
}

#[test]
fn a_vote_keeps_when_it_passed_and_when_the_last_of_it_was_answered() {
    let chain = network_with_notices();
    let all = Motion::Together(vec![sets(&chain, &[APP]), grant("one", &[APP])]);
    asks(&chain, &all);
    both_approve(&chain);
    let kept = passed(&chain, &all).unwrap();
    assert_eq!(kept.done(), Done::Whole);
    assert!(kept.answered >= kept.decision.height, "{kept:?}");
    let door = Motion::Door { open: true };
    for voter in [ADAS, BOBS] {
        sends(&chain, voter, &Op::Vote(door.clone())).unwrap();
    }
    let kept = passed(&chain, &door).unwrap();
    assert_eq!(kept.answered, kept.decision.height);
}

#[test]
fn a_vote_that_passes_again_is_told_anew_and_taken_back_once_all_of_it_is_done() {
    let mut chain = network_with_notices();
    chain.seat::<Feed>("halo");
    let motion = Motion::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(&"two".to_owned()),
    };
    let passes = |chain: &MockChain| {
        for voter in [ADAS, BOBS] {
            sends(chain, voter, &Op::Vote(motion.clone())).unwrap();
        }
        let told = results(chain).into_iter();
        told.map(|report| report.relations.len())
            .collect::<Vec<_>>()
    };
    assert_eq!(passes(&chain), [2]);
    assert_eq!(passes(&chain), [2, 0, 2]);
    chain.seat::<super::together::Slots>("halo");
    assert_eq!(passes(&chain), [2, 0, 2, 0]);
    assert_eq!(link(&chain, &motion).1, "Approved");
}

#[test]
fn a_vote_all_of_which_was_carried_out_is_told_to_who_asked_alone() {
    let chain = network_with_notices();
    let all = Motion::Together(vec![sets(&chain, &[APP]), grant("one", &[APP])]);
    asks(&chain, &all);
    both_approve(&chain);
    assert!(results(&chain).is_empty());
    let [told] = reported(&chain, ASK).try_into().unwrap();
    let to = told.relations.iter().map(|to| to.recipient);
    assert_eq!(to.collect::<Vec<_>>(), [ADA]);
    assert!(passed(&chain, &all).unwrap().left_out.is_empty());
    assert_eq!(link(&chain, &all).1, "Approved");
}

#[test]
fn the_votes_that_passed_are_listed_the_last_one_first_and_each_once() {
    let chain = network_with_notices();
    let (open, closed) = (Motion::Door { open: true }, Motion::Door { open: false });
    assert!(all_passed(&chain).is_empty());
    for motion in [&open, &closed, &open] {
        for voter in [ADAS, BOBS] {
            sends(&chain, voter, &Op::Vote(motion.clone())).unwrap();
        }
    }
    assert_eq!(all_passed(&chain), [Some(open), Some(closed)]);
}
