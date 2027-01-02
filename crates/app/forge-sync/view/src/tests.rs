//! The switch for harbor's code, as the link to it shows it.
use ::program::preview::{LinkAction, LinkOp};
use abi::open::Open;
use abi::role;
use crosspond_contract::offered::{GET_NEWER, TRY_AGAIN, TURN_OFF, TURN_ON};
use crosspond_role::{self as crosspond, Contract as Crosspond};
use forge_sync_contract::{self as contract, Contract, Copied, Copying, Op, ROLE};
use setting_view::testing::{
    self, Cast, READER, Votes, has_none, hears, part, press, reads, seated,
};
use validators_role::{Motion, Op as Ballot, Part};
use view::methods::{Call, HostRoute, NamedSubmit};
use view::prelude::*;
use view::testing::{TestAppContext, applied};
use vote_view::ui::NEEDS_AN_ACCOUNT;

use crate::CopiedCode;

const HARBOR: [u8; 32] = [9; 32];
const REPO: &str = "programs";
const LOCAL: &str = "harbor-programs";
const WHY: &str = "the node at https://harbor.example refused the proof: HTTP 502";
/// The button of the first thing forge-sync offers, and of the second.
const PRESS: &str = "switch-press-0";
const SECOND: &str = "switch-press-1";
const OPENS: &str = "switch-opens";

fn copies() -> Op {
    Op::Copy {
        network: HARBOR,
        repo: REPO.into(),
        local: LOCAL.into(),
    }
}

fn ends() -> Op {
    Op::EndCopy {
        network: HARBOR,
        repo: REPO.into(),
    }
}

fn by_forge_sync(op: &Op) -> Part {
    part(ROLE, abi::encode(op))
}

fn sends(label: &str, program: &str, op: Vec<u8>) -> LinkAction {
    LinkAction {
        label: label.into(),
        sends: vec![LinkOp {
            program: program.into(),
            op,
        }],
    }
}

fn decides(label: &str, op: &Op) -> LinkAction {
    let vote = Ballot::Vote(by_forge_sync(op).motion());
    sends(label, role::VALIDATORS, abi::encode(&vote))
}

/// What it offers a reader others have to agree with.
fn asks(label: &str, op: &Op) -> LinkAction {
    let ask = Ballot::Propose {
        motion: by_forge_sync(op).motion(),
        note: "Copies the code harbor keeps as programs.".into(),
        from: None,
    };
    sends(label, role::VALIDATORS, abi::encode(&ask))
}

fn syncs(label: &str) -> LinkAction {
    let sync = Op::Sync {
        local: LOCAL.into(),
    };
    sends(label, contract::PROGRAM, abi::encode(&sync))
}

fn copied(stands: Copying) -> Option<Copied> {
    Some(Copied {
        local: LOCAL.into(),
        page: Some(format!("@ducktape-industries/forge/{LOCAL}")),
        stands,
    })
}

fn opens(
    copied: Option<Copied>,
    offers: Vec<LinkAction>,
    votes: Votes,
    network: [u8; 32],
) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.host().handle::<Query<Contract>>(move |query| {
        use contract::{Query as Ask, Reply};
        Ok(match query {
            Ask::Copied { network, repo } => {
                let is_harbors = (network, repo.as_str()) == (HARBOR, REPO);
                Reply::Copied(copied.clone().filter(|_| is_harbors))
            }
            Ask::LinkActions { reader, .. } => {
                assert_eq!(reader, READER);
                Reply::LinkActions(offers.clone())
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host().handle::<Query<Crosspond>>(|query| {
        use crosspond::{Query as Ask, Reply};
        Ok(match query {
            Ask::To { .. } => Reply::Linked {
                links: Vec::new(),
                next: None,
            },
            Ask::Unlinked { network } => {
                let harbor = crosspond::Unlinked {
                    name: "harbor".into(),
                    why: Some(WHY.into()),
                };
                Reply::Unlinked((network == HARBOR).then(|| Open::of(&harbor)))
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
    let held = testing::answers(&cx, votes);
    cx.host().handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    cx.open::<CopiedCode>();
    seated(&mut cx, &held);
    let route = format!(
        "code/{}/https/harbor.example:8443/{REPO}",
        abi::hex(&network)
    );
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
fn each_way_it_stands_says_what_there_is_and_offers_what_forge_sync_offers() {
    let on = decides(TURN_ON, &copies());
    let off = decides(TURN_OFF, &ends());
    let could = "Turn this on to keep a copy of harbor’s source code in Forge, where everyone here and your agents can read it.";
    let failed = Copying::Failed {
        why: "no room".into(),
    };
    for (stands, offered, words) in [
        (None, vec![on.clone()], format!("Off. {could}")),
        (
            copied(Copying::Shut),
            vec![on.clone()],
            format!("Off. {could}"),
        ),
        (
            copied(Copying::LinkClosed),
            vec![on],
            format!("Stopped, because the connection to harbor has ended. {could}"),
        ),
        (
            copied(Copying::Connecting),
            vec![syncs(TRY_AGAIN), off.clone()],
            format!("Could not connect to harbor: {WHY}"),
        ),
        (
            copied(Copying::Syncing),
            vec![off.clone()],
            "Copying it to Forge… This can take a few minutes.".to_owned(),
        ),
        (
            copied(Copying::InStep),
            vec![syncs(GET_NEWER), off.clone()],
            "On. It is in Forge, as it was when it was last copied.".to_owned(),
        ),
        (
            copied(failed),
            vec![syncs(TRY_AGAIN), off],
            "It could not be copied: no room".to_owned(),
        ),
    ] {
        let has_a_page = stands.is_some();
        let labels: Vec<String> = offered.iter().map(|offer| offer.label.clone()).collect();
        let cx = opens(stands, offered, Votes::alone(), HARBOR);
        reads(&cx, &["Code from harbor", &words]);
        assert_eq!(cx.find(SECOND).is_some(), labels.len() == 2, "{labels:?}");
        assert_eq!(cx.find(OPENS).is_some(), has_a_page, "{words}");
    }
}

#[test]
fn a_press_sends_what_forge_sync_wrote_for_it() {
    let newer = syncs(GET_NEWER);
    let offers = vec![newer.clone(), decides(TURN_OFF, &ends())];
    let mut cx = opens(copied(Copying::InStep), offers, Votes::alone(), HARBOR);
    press(&mut cx, PRESS);
    assert_eq!(sent(&cx), what(&newer));
    hears(&cx, "Getting what’s new: Code from harbor");

    let on = asks(TURN_ON, &copies());
    let mut cx = opens(None, vec![on.clone()], Votes::of_five(), HARBOR);
    says(&cx, "It changes once it is approved.");
    press(&mut cx, PRESS);
    assert_eq!(sent(&cx), what(&on));
    hears(&cx, "Asked for approval: Code from harbor");
}

#[test]
fn while_a_vote_that_turns_it_is_open_it_says_whom_that_waits_for_and_offers_no_press() {
    for (stands, op, label, words) in [
        (
            None,
            copies(),
            TURN_ON,
            "Turning it on waits for approval by person-3.",
        ),
        (
            copied(Copying::InStep),
            ends(),
            TURN_OFF,
            "Turning it off waits for approval by person-3.",
        ),
    ] {
        let cast = Cast {
            motion: Motion::Together(vec![by_forge_sync(&op)]),
            voters: vec![1],
            waits_on: vec![3],
        };
        let votes = Votes {
            open: vec![cast],
            ..Votes::of_five()
        };
        let cx = opens(stands, vec![asks(label, &op)], votes, HARBOR);
        says(&cx, words);
        has_none(&cx, &[PRESS]);
    }
}

/// Anybody can write such a link, and no name of its own comes with it.
#[test]
fn a_network_nothing_here_knows_has_no_switch() {
    let cx = opens(None, Vec::new(), Votes::alone(), [8; 32]);
    reads(
        &cx,
        &["This switch is for a workspace that this one does not know."],
    );
    has_none(&cx, &[PRESS]);
}

#[test]
fn a_link_that_names_no_switch_says_where_copies_stand_and_that_it_opened_nothing() {
    let mut cx = opens(None, Vec::new(), Votes::alone(), HARBOR);
    cx.simulate_link_to_nothing("nowhere");
    let stand = "Code copied here from other workspaces is in Forge, beside your own.";
    reads(&cx, &[stand]);
}

#[test]
fn a_reader_without_an_account_reads_how_it_stands_and_what_they_lack() {
    let votes = Votes {
        account: None,
        ..Votes::of_five()
    };
    let cx = opens(None, Vec::new(), votes, HARBOR);
    reads(&cx, &["Code from harbor"]);
    says(&cx, NEEDS_AN_ACCOUNT.said());
    has_none(&cx, &[PRESS]);
}
