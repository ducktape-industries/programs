use super::*;
use ownership::{Linked, Ownership, Party, Policy, Writers};

pub(super) fn owned(cx: &mut TestAppContext) {
    cx.host().handle::<Query<Ownership>>(|query| match query {
        ownership::Query::Policies {
            owner: Party::Account(7),
            ..
        } => Ok(ownership::Reply::Policies(page(vec![
            policy(16, "Only me", Party::Account(7), Writers::Owner, false),
            policy(
                93,
                "Old check",
                Party::Account(7),
                Writers::Listed(vec![Party::Account(9)]),
                true,
            ),
        ]))),
        ownership::Query::Policies {
            owner: Party::Group(4),
            ..
        } => Ok(ownership::Reply::Policies(page(vec![deploy(), switched()]))),
        ownership::Query::Policies { .. } => Ok(ownership::Reply::Policies(page(Vec::new()))),
        ownership::Query::Group { id: 4 } => Ok(ownership::Reply::Group(Some(ownership::Group {
            id: 4,
            manager: Party::Account(7),
            name: "deployers".into(),
        }))),
        ownership::Query::Members { group: 4, .. } => {
            Ok(ownership::Reply::Members(page(vec![7, 9])))
        }
        ownership::Query::SwitchedInto { policy, .. } => {
            let switched = (policy == 30).then_some(31);
            Ok(ownership::Reply::SwitchedInto(ownership::PageRows {
                items: switched.into_iter().collect(),
                next: None,
            }))
        }
        ownership::Query::Policy { id: 30 } => Ok(ownership::Reply::Policy(Some(deploy()))),
        ownership::Query::Policy { id: 31 } => Ok(ownership::Reply::Policy(Some(switched()))),
        ownership::Query::Linked { policy: 31, .. } => {
            Ok(ownership::Reply::Linked(page(vec![Linked {
                program: "chat".into(),
                key: b"channel/old\0\0".to_vec(),
            }])))
        }
        ownership::Query::Linked { policy: 30, .. } => {
            Ok(ownership::Reply::Linked(page(vec![Linked {
                program: "chat".into(),
                key: b"channel/general\0\0".to_vec(),
            }])))
        }
        query => panic!("{query:?}"),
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

fn deploy() -> Policy {
    policy(30, "deploy", Party::Group(4), Writers::Anyone, false)
}

fn switched() -> Policy {
    Policy {
        switched_to: Some(30),
        ..policy(31, "old deploy", Party::Group(4), Writers::Owner, true)
    }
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
fn a_policy_that_was_refused_is_read_again_by_a_press() {
    let (mut cx, _) = ready();
    cx.host()
        .refuse::<Query<Ownership>>("unavailable", "ownership is restarting");
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("policy/30".into());
    cx.run_until_parked();
    assert!(cx.has_text("ownership is restarting"), "{:?}", cx.texts());
    owned(&mut cx);
    cx.simulate_click("members-policy/policy-retry");
    cx.run_until_parked();
    assert!(cx.has_text("channel/general"), "{:?}", cx.texts());
}

#[test]
fn a_switched_policy_sends_its_items_to_the_policy_it_was_switched_to() {
    let (mut cx, _) = ready();
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("policy/31".into());
    cx.run_until_parked();
    for text in [
        "old deploy",
        "Retired",
        "Replaced by #30",
        "Its items follow #30 now.",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(!cx.has_text("channel/old"), "{:?}", cx.texts());
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("policy/30".into());
    cx.run_until_parked();
    assert!(cx.has_text("channel/general"), "{:?}", cx.texts());
    cx.simulate_click("members-policy/more");
    cx.run_until_parked();
    for text in ["channel/general", "channel/old", "chat · from #31"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(
        cx.find("members-policy/more").is_none(),
        "every policy switched into it is read"
    );
}

#[test]
fn a_link_to_a_group_shows_its_manager_members_and_policies_and_one_opens_its_page() {
    let (mut cx, _) = ready();
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("group/4".into());
    cx.run_until_parked();
    for text in [
        "deployers",
        "Group #4",
        "Managed by",
        "eddy",
        "scout",
        "account 9",
        "deploy",
        "old deploy",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(cx.find("members-policies-more").is_none());
    assert!(cx.find("members-group-members-more").is_none());
    cx.simulate_click("members-policy-30");
    cx.run_until_parked();
    for text in [
        "Policy #30",
        "Owner",
        "deployers (group)",
        "Can edit",
        "Anyone",
        "In use",
        "Under this policy",
        "channel/general",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.simulate_click("members-policy/owner/link");
    assert_eq!(
        cx.host()
            .visited(view::methods::LinkPlace::Here)
            .last()
            .map(String::as_str),
        Some("duck://testnet-0a1b2c3d/identity/group/4")
    );
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("group/4".into());
    cx.run_until_parked();
    cx.simulate_click("members-group-member-9");
    cx.run_until_parked();
    assert!(cx.has_text("scout's bio"), "{:?}", cx.texts());
}

#[test]
fn a_policy_that_names_many_groups_opens_as_soon_as_one_that_names_one() {
    let waited = |groups: u64| {
        let (mut cx, _) = ready();
        let named = Writers::Listed((1..=groups).map(Party::Group).collect());
        let shared = policy(50, "shared", Party::Account(7), named, false);
        cx.host().handle::<Query<Ownership>>(move |query| {
            Ok(match query {
                ownership::Query::Policy { id: 50 } => {
                    ownership::Reply::Policy(Some(shared.clone()))
                }
                ownership::Query::Group { id } => ownership::Reply::Group(Some(ownership::Group {
                    id,
                    manager: Party::Account(7),
                    name: format!("team {id}"),
                })),
                ownership::Query::SwitchedInto { .. } => {
                    ownership::Reply::SwitchedInto(ownership::PageRows {
                        items: Vec::new(),
                        next: None,
                    })
                }
                ownership::Query::Linked { .. } => ownership::Reply::Linked(page(Vec::new())),
                query => panic!("{query:?}"),
            })
        });
        cx.host()
            .stream::<view::methods::HostRoute>()
            .send("policy/50".into());
        cx.run_until_parked();
        let last = format!("team {groups} (group)");
        assert!(cx.has_text(&last), "{last}: {:?}", cx.texts());
        cx.reports().len()
    };
    assert_eq!(
        waited(1),
        waited(8),
        "each group is asked while the others answer"
    );
}
