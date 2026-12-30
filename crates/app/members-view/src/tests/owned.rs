use super::*;
use abi::open::Open;
use ownership_role::{
    Contract as Ownership, Grouped, Party, Policy, Query as Asks, Reply, WhichGroup, WhichMembers,
    Writers,
};

pub(super) const SHARING: &str = "acme/sharing";

/// A program of another make keeps who may change what, and shows it on a screen of its own.
pub(super) fn owned(cx: &mut TestAppContext) {
    owned_by(cx, false);
}

/// The same, where the reader is one of those who own the network or not.
pub(super) fn owned_by(cx: &mut TestAppContext, the_reader: bool) {
    let owners = move |asked: Vec<u64>| Grouped {
        id: 1,
        name: "Owners".into(),
        manager: Party::Group(1),
        members: page(asked.into_iter().filter(|_| the_reader).collect()).into(),
    };
    cx.host().fills(abi::role::OWNERSHIP, Some(SHARING));
    cx.host()
        .handle::<Query<Ownership>>(move |asked| match asked {
            Asks::GroupWith {
                of: WhichGroup::Owners,
                members: WhichMembers::These(asked),
            } => {
                assert_eq!(asked.len(), 1, "whether the reader is one of them");
                Ok(Reply::GroupWith(Some(Open::of(&owners(asked)))))
            }
            Asks::Policies {
                owner: Party::Account(7),
                ..
            } => Ok(Reply::Policies(page(vec![
                policy(16, "Only me", Party::Account(7), Writers::Owner, false),
                policy(
                    93,
                    "Old check",
                    Party::Account(7),
                    Writers::Listed(vec![Party::Account(9)]),
                    true,
                ),
            ]))),
            Asks::Policies { .. } => Ok(Reply::Policies(page(Vec::new()))),
            asked => panic!("{asked:?}"),
        });
}

fn policy(id: u64, name: &str, owner: Party, write: Writers, retired: bool) -> Policy {
    Policy {
        id,
        name: name.into(),
        owner,
        retired,
        switched_to: None,
        write,
    }
}

pub(super) fn words(node: &Node) -> String {
    let own = node.text().map(ToString::to_string).unwrap_or_default();
    node.children()
        .iter()
        .map(words)
        .fold(own, |all, more| all + &more)
}

#[test]
fn a_member_lists_the_policies_they_own_and_a_retired_one_says_so() {
    let (mut cx, _) = ready();
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    for text in [
        "Policies",
        "Only me",
        "Only you",
        "Old check",
        "You and scout",
        "Retired",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(
        cx.find("members-policies-more").is_none(),
        "a listing that ended offers no more"
    );
}

#[test]
fn a_policy_and_a_link_to_one_or_to_a_team_open_on_the_screen_of_whoever_keeps_them() {
    let last = |cx: &TestAppContext| {
        let opened = cx.host().visited(view::methods::LinkPlace::Here);
        opened.last().cloned().unwrap_or_default()
    };
    let theirs = |place: &str| format!("duck://testnet-0a1b2c3d/@{SHARING}/{place}");
    let (mut cx, _) = ready();
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    cx.simulate_click("members-policy-93");
    assert_eq!(last(&cx), theirs("policy/93"));
    for place in ["policy/30", "group/4"] {
        let routes = cx.host().stream::<view::methods::HostRoute>();
        routes.send(place.into());
        cx.run_until_parked();
        assert_eq!(last(&cx), theirs(place));
    }
}

#[test]
fn where_nothing_keeps_policies_a_link_to_one_says_that_it_opens_nothing() {
    let (mut cx, _) = ready();
    cx.host().fills(abi::role::OWNERSHIP, None);
    cx.run_until_parked();
    let routes = cx.host().stream::<view::methods::HostRoute>();
    routes.send("policy/30".into());
    cx.run_until_parked();
    assert!(cx.find(view::design::OPENS_NOTHING).is_some());
}

fn holds_an_unseen_line(cx: &TestAppContext, node: &Node) -> bool {
    let opacity = node.style().and_then(|style| cx.styles()[style].opacity);
    let mut within = node.children().iter();
    opacity == Some(0.) || within.any(|child| holds_an_unseen_line(cx, child))
}

#[test]
fn a_policys_writers_are_unseen_until_they_are_named() {
    let (mut cx, _) = ready();
    cx.host().handle::<Query<Ownership>>(|query| match query {
        Asks::Policies {
            owner: Party::Account(7),
            ..
        } => Ok(Reply::Policies(page(vec![policy(
            93,
            "Rota",
            Party::Account(7),
            Writers::Listed(vec![Party::Account(21)]),
            false,
        )]))),
        Asks::Policies { .. } => Ok(Reply::Policies(page(Vec::new()))),
        query => panic!("{query:?}"),
    });
    let everyone_and_iris = || {
        let mut accounts = everyone();
        accounts.push(person(21, "iris", vec![key(b"\x15", "phone")]));
        accounts
    };
    let known = knows(everyone_and_iris());
    cx.host().handle_or_hold::<Query<Identity>>(move |query| {
        (!asks_who(&query, 21)).then(|| known(query))
    });
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    assert!(cx.has_text("Rota"), "{:?}", cx.texts());
    assert!(holds_an_unseen_line(&cx, cx.node("members-policy-93")));
    cx.host()
        .handle::<Query<Identity>>(knows(everyone_and_iris()));
    cx.host().answer_held::<Query<Identity>>();
    cx.run_until_parked();
    assert!(cx.has_text("You and iris"), "{:?}", cx.texts());
    assert!(!holds_an_unseen_line(&cx, cx.node("members-policy-93")));
}
