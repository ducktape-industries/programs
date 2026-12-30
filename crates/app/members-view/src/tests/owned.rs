use super::*;
use ownership::{Linked, Ownership, Party, Policy, Writers};
use resource_trait::{Address, Described, Resource, What};
use store::KeyCodec;

const CHAT: &str = "ducktape-industries/chat";
const CONVERSATIONS: &str = "ducktape-industries/conversations";
const READ: &str = "m-read";
const ROTA: &str = "channel-18dfc9ee24ae12b0-1792373185647148";

pub(super) fn owned(cx: &mut TestAppContext) {
    cx.host()
        .handle::<Query<resource_trait::Asked>>(|query| match query {
            resource_trait::Query::Describe {
                what: What::Object { kind, id, .. },
            } => {
                let at = Address::of(Resource::new(CHAT, &kind, &id));
                let described = (id == ROTA).then(|| Described {
                    at,
                    seq: None,
                    label: Some(resource_trait::Label {
                        title: "rota".into(),
                        path: vec![id],
                    }),
                });
                Ok(resource_trait::Reply::Described(described))
            }
            query => panic!("{query:?}"),
        });
    cx.host()
        .handle::<Query<messaging_trait::Asked>>(|query| match query {
            messaging_trait::Query::Message { message_id, .. } if message_id == READ => {
                let said = messaging_trait::Message {
                    blocks: vec![messaging_trait::Block::paragraph("The rota is up")],
                    ..messaging_trait::Message::by(Principal::Account(7))
                };
                Ok(messaging_trait::Reply::Message(Some(said)))
            }
            messaging_trait::Query::Message { .. } => Err(Error::new(
                "unauthorized",
                "dm-7-8 is kept to its readers: you are not one",
            )),
            query => panic!("{query:?}"),
        });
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
        ownership::Query::Policy { id: 32 } => Ok(ownership::Reply::Policy(Some(shared()))),
        ownership::Query::Linked { policy: 32, .. } => {
            let message = |id| Linked {
                program: CONVERSATIONS.into(),
                key: under("message-id/", id),
            };
            Ok(ownership::Reply::Linked(page(vec![
                message(READ),
                message("m-kept"),
            ])))
        }
        ownership::Query::Linked { policy: 31, .. } => {
            let conversation = [b"conversations/".as_slice(), &9_u64.to_be_bytes()].concat();
            let rows = vec![
                Linked {
                    program: CHAT.into(),
                    key: room_key("old-rota"),
                },
                Linked {
                    program: "ducktape-industries/harness".into(),
                    key: conversation,
                },
            ];
            Ok(ownership::Reply::Linked(page(rows)))
        }
        ownership::Query::Linked { policy: 30, .. } => {
            Ok(ownership::Reply::Linked(page(vec![Linked {
                program: CHAT.into(),
                key: room_key(ROTA),
            }])))
        }
        query => panic!("{query:?}"),
    });
}

/// The key a program keeps `id` under in the table of that name.
fn under(table: &str, id: &str) -> Vec<u8> {
    let mut key = table.as_bytes().to_vec();
    id.to_owned().encode_key(&mut key);
    key
}

fn room_key(id: &str) -> Vec<u8> {
    under("channel/", id)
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

fn shared() -> Policy {
    let listed = Writers::Listed(vec![Party::Account(9), Party::Group(4)]);
    policy(32, "rota", Party::Account(7), listed, false)
}

pub(super) fn words(node: &Node) -> String {
    let own = node.text().map(ToString::to_string).unwrap_or_default();
    node.children()
        .iter()
        .map(words)
        .fold(own, |all, more| all + &more)
}

#[test]
fn what_follows_an_editors_name_stands_inside_its_link() {
    let (mut cx, _) = ready();
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("policy/32".into());
    cx.run_until_parked();
    let editor = |key: &str| words(cx.node(&format!("members-policy/editor/{key}")));
    assert_eq!(editor("account-7"), "eddy,");
    assert_eq!(editor("account-9"), "scout and");
    assert_eq!(editor("group-4"), "deployers (group)");
}

#[test]
fn on_a_phone_the_editors_are_one_sentence_and_each_name_in_it_opens_its_page() {
    let (mut cx, _) = ready();
    super::phone::on_a_phone(&mut cx);
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("policy/32".into());
    cx.run_until_parked();
    let named = "members-policy/editors/named";
    assert_eq!(words(cx.node(named)), "eddy, scout and deployers (group)");
    for (at, page) in [(0, "7"), (1, "9"), (2, "group/4")] {
        cx.simulate_rich_click(named, at);
        let opened = cx.host().visited(view::methods::LinkPlace::Here);
        let link = format!("duck://testnet-0a1b2c3d/identity/{page}");
        assert_eq!(opened.last(), Some(&link));
    }
}

#[test]
fn a_message_kept_from_the_reader_says_so_and_the_others_stand() {
    let (mut cx, _) = ready();
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("policy/32".into());
    cx.run_until_parked();
    for text in ["The rota is up", "A message you can't read"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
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
    let says_which = cx
        .texts()
        .iter()
        .filter(|text| *text == "Policy #30")
        .count();
    assert_eq!(says_which, 1, "{:?}", cx.texts());
    owned(&mut cx);
    cx.simulate_click("members-policy/policy-retry");
    cx.run_until_parked();
    assert!(cx.has_text("rota"), "{:?}", cx.texts());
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
    assert!(!cx.has_text("A room that is gone"), "{:?}", cx.texts());
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("policy/30".into());
    cx.run_until_parked();
    assert!(cx.has_text("rota"), "{:?}", cx.texts());
    cx.simulate_click("members-policy/more");
    cx.run_until_parked();
    for text in [
        "rota",
        "Chat channels",
        "A room that is gone",
        "Chat channels · from #31",
        "scout",
        "Agents' conversations · from #31",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(
        cx.find("members-policy/more").is_none(),
        "every policy switched into it is read"
    );
    let room = |id: &str| {
        let key: String = (room_key(id).iter())
            .map(|byte| format!("{byte:02x}"))
            .collect();
        format!("members-policy/item/{}/{key}", CHAT)
    };
    cx.simulate_click(&room(ROTA));
    let opened = cx.host().visited(view::methods::LinkPlace::Here);
    let [link] = opened.as_slice() else {
        panic!("one press opens one room: {opened:?}")
    };
    assert!(link.ends_with(&format!("/chat/{ROTA}")), "{link}");
    let gone = cx.interactivity(&room("old-rota"));
    assert_eq!(gone.role, None, "a room that is gone opens nothing");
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
        "rota",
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

fn holds_an_unseen_line(cx: &TestAppContext, node: &Node) -> bool {
    let opacity = node.style().and_then(|style| cx.styles()[style].opacity);
    let mut within = node.children().iter();
    opacity == Some(0.) || within.any(|child| holds_an_unseen_line(cx, child))
}

#[test]
fn a_policys_writers_are_unseen_until_they_are_named() {
    let (mut cx, _) = ready();
    cx.host().handle::<Query<Ownership>>(|query| match query {
        ownership::Query::Policies {
            owner: Party::Account(7),
            ..
        } => Ok(ownership::Reply::Policies(page(vec![policy(
            93,
            "Rota",
            Party::Account(7),
            Writers::Listed(vec![Party::Account(21)]),
            false,
        )]))),
        ownership::Query::Policies { .. } => Ok(ownership::Reply::Policies(page(Vec::new()))),
        query => panic!("{query:?}"),
    });
    let everyone_and_iris = || {
        let mut accounts = everyone();
        accounts.push(person(21, "iris", vec![key(b"\x15", "phone")]));
        accounts
    };
    let known = knows(everyone_and_iris());
    cx.host().handle_or_hold::<Query<Identity>>(move |query| {
        let asks_for_iris = match &query {
            identity::Query::Faces { accounts } => accounts.contains(&21),
            _ => false,
        };
        (!asks_for_iris).then(|| known(query))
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
