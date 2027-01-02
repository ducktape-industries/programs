//! The switch for harbor's updates, as the link to it shows it.
use ::program::preview::LinkOp;
use crosspond_contract::offered::{TRY_AGAIN, TURN_OFF, TURN_ON};
use validators_role::Op as Ballot;
use view::methods::{Call, HostRoute};
use vote_view::ui::NEEDS_AN_ACCOUNT;

use super::*;

/// The button of the first thing release offers, and of the second.
const PRESS: &str = "switch-press-0";
const SECOND: &str = "switch-press-1";
const ONCE_APPROVED: &str = "It changes once it is approved.";

fn follows_harbor() -> Op {
    Op::FollowNetwork {
        network: HARBOR,
        channel: STABLE.into(),
        auto: true,
        ring: Some(READER),
    }
}

fn unfollows_harbor() -> Op {
    Op::UnfollowNetwork {
        network: HARBOR,
        channel: STABLE.into(),
    }
}

fn votes(label: &str, op: &Ballot) -> LinkAction {
    LinkAction {
        label: label.into(),
        sends: vec![LinkOp {
            program: role::VALIDATORS.into(),
            op: abi::encode(op),
        }],
    }
}

/// What a press offers whoever decides alone.
fn decides(label: &str, op: &Op) -> LinkAction {
    votes(label, &Ballot::Vote(by_release(op).motion()))
}

/// What it offers a reader others have to agree with.
fn asks(label: &str, op: &Op) -> LinkAction {
    let ask = Ballot::Propose {
        motion: by_release(op).motion(),
        note: "New versions install by themselves.".into(),
        from: None,
    };
    votes(label, &ask)
}

fn tries_again() -> LinkAction {
    let seek = Links::Seek { network: HARBOR };
    LinkAction {
        label: TRY_AGAIN.into(),
        sends: vec![LinkOp {
            program: "acme/links".into(),
            op: abi::encode(&seek),
        }],
    }
}

fn followed(auto: bool, state: Option<State>) -> Option<Followed> {
    Some(Followed {
        auto,
        ring: Some(READER),
        state,
    })
}

fn offers(followed: Option<Followed>, offers: Vec<LinkAction>) -> Releases {
    Releases {
        followed,
        offers,
        may_update: Some(true),
        has_asked: true,
        ..Releases::follows_sealpond()
    }
}

fn opens(releases: Releases, votes: Votes, network: [u8; 32]) -> TestAppContext {
    let (mut cx, _) = shows_on_chain(releases, votes);
    cx.host().handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    let route = format!("from/{}/https/harbor.example:8443", abi::hex(&network));
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    cx
}

fn says(cx: &TestAppContext, words: &str) {
    let shown = cx.texts();
    assert!(
        shown.iter().any(|shown| shown.contains(words)),
        "{words}: {shown:?}"
    );
}

fn sent(cx: &TestAppContext) -> Vec<Call> {
    cx.host().requests::<NamedSubmit>()
}

fn what(offer: &LinkAction) -> Vec<Call> {
    let sends = offer.sends.iter();
    let sends = sends.map(|LinkOp { program, op }| Call {
        target: program.clone(),
        body: op.clone(),
    });
    sends.collect()
}

#[test]
fn each_way_it_stands_says_what_it_does_and_offers_what_release_offers() {
    let on = decides(TURN_ON, &follows_harbor());
    let off = decides(TURN_OFF, &unfollows_harbor());
    let refused = State::Refused {
        why: "it follows nobody".into(),
    };
    for (stands, offered, words) in [
        (
            None,
            vec![on.clone()],
            "Off. Turn this on only if you trust harbor to change your apps. Updates can install for everyone without asking you first.",
        ),
        (
            followed(true, Some(State::Following)),
            vec![off.clone()],
            "On. New versions, security fixes among them, install here by themselves.",
        ),
        (
            followed(false, Some(State::Following)),
            vec![off.clone()],
            "On. Each new version waits in Software until you approve it.",
        ),
        (
            followed(true, Some(refused)),
            vec![off.clone()],
            "On. It does not send its updates here: it follows nobody",
        ),
        (
            followed(true, Some(State::LinkClosed)),
            vec![on],
            "Stopped, because the connection to harbor has ended. Turn this on only if you trust harbor to change your apps. Updates can install for everyone without asking you first.",
        ),
    ] {
        let label = offered[0].label.clone();
        let cx = opens(offers(stands, offered), Votes::alone(), HARBOR);
        reads(&cx, &["Updates from harbor", words, &label]);
        has_none(&cx, &[SECOND, SWITCH, UNFOLLOW]);
    }
}

#[test]
fn a_try_that_failed_says_why_and_is_made_again_or_given_up() {
    let off = decides(TURN_OFF, &unfollows_harbor());
    let releases = offers(followed(true, None), vec![tries_again(), off]);
    let mut cx = opens(releases.clone(), Votes::alone(), HARBOR);
    let why = format!("Could not connect to harbor: {WHY}");
    reads(&cx, &[&why, TRY_AGAIN, TURN_OFF]);
    press(&mut cx, PRESS);
    assert_eq!(sent(&cx), what(&tries_again()));
    hears(&cx, "Trying again: Updates from harbor");
    assert!(cx.find(SECOND).is_some(), "{:?}", cx.texts());

    let unserved = Releases {
        egress_runs: false,
        ..releases
    };
    let cx = opens(unserved, Votes::alone(), HARBOR);
    says(&cx, "Not linked yet: no computer here runs Web access");
}

#[test]
fn whom_it_asks_stands_before_the_press_and_what_is_sent_is_releases_own() {
    let on = asks(TURN_ON, &follows_harbor());
    let mut cx = opens(offers(None, vec![on.clone()]), Votes::of_five(), HARBOR);
    says(&cx, ONCE_APPROVED);
    press(&mut cx, PRESS);
    assert_eq!(sent(&cx), what(&on));
    hears(&cx, "Asked for approval: Updates from harbor");

    let alone = decides(TURN_ON, &follows_harbor());
    let cx = opens(offers(None, vec![alone]), Votes::alone(), HARBOR);
    let shown = cx.texts();
    assert!(
        !shown.iter().any(|shown| shown.contains(ONCE_APPROVED)),
        "{shown:?}"
    );
}

/// The vote somebody else opened has release tell them, so it is known by what it does.
#[test]
fn while_a_vote_that_turns_it_is_open_it_says_whom_that_waits_for_and_offers_no_press() {
    let theirs = Op::FollowNetwork {
        network: HARBOR,
        channel: STABLE.into(),
        auto: true,
        ring: Some(15),
    };
    let on = Motion::Together(vec![by_release(&theirs), lets_release_update()]);
    let off = by_release(&unfollows_harbor()).motion();
    let follows = followed(true, Some(State::Following));
    for (stands, motion, offered, words) in [
        (
            None,
            on,
            asks(TURN_ON, &follows_harbor()),
            "Off. Turning it on waits for approval by person-3.",
        ),
        (
            follows,
            off,
            asks(TURN_OFF, &unfollows_harbor()),
            "On. Turning it off waits for approval by person-3.",
        ),
    ] {
        let cast = Cast {
            motion,
            voters: vec![1],
            waits_on: vec![3],
        };
        let votes = Votes {
            open: vec![cast],
            ..Votes::of_five()
        };
        let cx = opens(offers(stands, vec![offered]), votes, HARBOR);
        reads(&cx, &[words]);
        has_none(&cx, &[PRESS]);
    }
}

/// Anybody can write such a link, and no name of its own comes with it.
#[test]
fn a_network_nothing_here_knows_has_no_switch() {
    let cx = opens(offers(None, Vec::new()), Votes::alone(), [8; 32]);
    reads(
        &cx,
        &["This switch is for a workspace that this one does not know."],
    );
    has_none(&cx, &[PRESS]);
}

#[test]
fn a_reader_without_an_account_reads_how_it_stands_and_what_they_lack() {
    let votes = Votes {
        account: None,
        ..Votes::of_five()
    };
    let cx = opens(offers(None, Vec::new()), votes, HARBOR);
    reads(&cx, &["Updates from harbor"]);
    says(&cx, NEEDS_AN_ACCOUNT.said());
    has_none(&cx, &[PRESS]);
}
