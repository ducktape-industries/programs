//! The view against a fake network where ownership fills its role, a program of another make keeps the people, and
//! others keep the rooms, the messages and the agents under the policies.
use identity_role::{Contract as People, Known, Profile};
use ownership_contract::{
    Contract as Ownership, Linked, PROGRAM, PageResponse, PageRows, Party, Policy, Query as Asks,
    Reply, Scope, ScopeDefault, Writers,
};
use ownership_role::{Grouped, WhichGroup, WhichMembers};
use view::methods::{HostRoute, LinkPlace, Query};
use view::testing::TestAppContext;
use view::wire::Node;

use super::*;

mod mine;
mod policy;
mod team;

const PEOPLE: &str = "acme/people";
const ROOMS: &str = "acme/rooms";
const TALKS: &str = "acme/talks";
const AGENTS: &str = "acme/agents";
const CHAIN: &str = "testnet#0a1b2c3d";
const DEPLOYERS: u64 = 4;

/// What the code of each program states it keeps for owners, one kind of them with no words of its own.
const STATED: [(&str, &[u8]); 4] = [
    (ROOMS, b"chat.channel\tchannel/\ten\tChat channels\n"),
    (TALKS, b"chat.message\tmessage-id/\ten\tChat messages\n"),
    (
        AGENTS,
        b"harness.agent-conversation\tconversations/\ten\tAgents' conversations\n",
    ),
    (
        "acme/shop",
        "shop.order\torder/\ten\tOrders\tko\t주문\nshop.shelf\tshelf/\n".as_bytes(),
    ),
];

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 42,
        items,
        next: None,
    }
}

fn rows<T>(items: Vec<T>) -> PageRows<T> {
    PageRows { items, next: None }
}

fn policy(id: u64, name: &str, owner: Party, write: Writers) -> Policy {
    Policy {
        id,
        owner,
        name: name.into(),
        write,
        retired: false,
        switched_to: None,
    }
}

fn own(id: u64, name: &str, write: Writers) -> Policy {
    policy(id, name, Party::Account(7), write)
}

/// The policies there are but for the reader's own list: one of a team's, the one switched into it, and one that
/// names people and the team.
fn standing(id: u64) -> Option<Policy> {
    let teams = |name, write| policy(id, name, Party::Group(DEPLOYERS), write);
    match id {
        30 => Some(teams("deploy", Writers::Anyone)),
        31 => Some(Policy {
            retired: true,
            switched_to: Some(30),
            ..teams("old deploy", Writers::Owner)
        }),
        32 => {
            let listed = vec![Party::Account(9), Party::Group(DEPLOYERS)];
            Some(own(id, "rota", Writers::Listed(listed)))
        }
        _ => None,
    }
}

fn grouped(id: u64, members: WhichMembers) -> Option<Grouped> {
    let members = match members {
        WhichMembers::All(_) => vec![7, 9],
        WhichMembers::These(_) => Vec::new(),
    };
    (id == DEPLOYERS).then(|| Grouped {
        id,
        name: "deployers".into(),
        manager: Party::Account(7),
        members: rows(members),
    })
}

/// What ownership answers where the reader's own policy 2 is called `name` and lets `team` write.
fn answered(asked: Asks, name: &str, team: &Writers) -> Reply {
    let none_of_theirs = || Reply::Policies(page(Vec::new()));
    match asked {
        Asks::Policies { owner, .. } => match owner {
            Party::Account(7) => Reply::Policies(page(vec![
                own(1, ownership_contract::OPEN_POLICY, Writers::Anyone),
                own(2, name, team.clone()),
                own(3, ownership_contract::ONLY_ME, Writers::Owner),
            ])),
            Party::Group(DEPLOYERS) => {
                Reply::Policies(page([30, 31].into_iter().filter_map(standing).collect()))
            }
            _ => none_of_theirs(),
        },
        Asks::Open { owner } => Reply::Open((owner == Party::Account(7)).then_some(1)),
        Asks::OnlyMe { owner } => Reply::OnlyMe((owner == Party::Account(7)).then_some(3)),
        Asks::Defaults { owner, .. } => {
            let on_2 = |scope| ScopeDefault { scope, policy: 2 };
            let of_7 = vec![
                on_2(Scope::Kind("chat.message".into())),
                on_2(Scope::Program("acme/files".into())),
            ];
            let defaults = if owner == Party::Account(7) {
                of_7
            } else {
                Vec::new()
            };
            Reply::Defaults(page(defaults))
        }
        Asks::Policy { id } => Reply::Policy(standing(id)),
        Asks::SwitchedInto { policy, .. } => {
            let switched = (policy == 30).then_some(31);
            Reply::SwitchedInto(rows(switched.into_iter().collect()))
        }
        Asks::Linked { policy, .. } => Reply::Linked(page(under(policy))),
        Asks::GroupWith {
            of: WhichGroup::Number(id),
            members,
        } => {
            let team = grouped(id, members);
            Reply::GroupWith(team.as_ref().map(abi::open::Open::of))
        }
        asked => panic!("unexpected ownership query: {asked:?}"),
    }
}

fn under(policy: u64) -> Vec<Linked> {
    let linked = |program: &str, key| Linked {
        program: program.into(),
        key,
    };
    match policy {
        2 => vec![linked(ROOMS, vec![1]); 3],
        30 => vec![linked(ROOMS, policy::room_key(policy::ROTA))],
        31 => vec![
            linked(ROOMS, policy::room_key("old-rota")),
            linked(AGENTS, policy::conversations_key(9)),
        ],
        32 => vec![
            linked(TALKS, policy::message_key(policy::READ)),
            linked(TALKS, policy::message_key(policy::KEPT)),
        ],
        _ => Vec::new(),
    }
}

fn team_is(cx: &TestAppContext, name: &'static str, team: Writers) {
    cx.host()
        .handle::<Query<Ownership>>(move |asked| Ok(answered(asked, name, &team)));
}

fn people() -> [Known; 2] {
    [(7, "Maya"), (9, "Ada")].map(|(number, name)| {
        Known::from(Profile {
            number,
            name: name.into(),
            kind: identity_role::Kind::User,
        })
    })
}

fn respond(cx: &TestAppContext) {
    let host = cx.host();
    host.fills(abi::role::OWNERSHIP, Some(PROGRAM));
    host.fills(abi::role::IDENTITY, Some(PEOPLE));
    host.carries(program::owns::SECTION, &STATED);
    host.runs(&[ROOMS]);
    host.handle::<view::methods::BlobSection>(|_| {
        let titled = b"ducktape.view.manifest\nRooms\n\n\n640\n0123abcd\n\n\nnone\n";
        Ok(Some(view::methods::Sectioned {
            section: Some(titled.to_vec()),
        }))
    });
    host.handle::<Query<People>>(|asked| {
        let found = identity_role::mock::found(&people(), &asked);
        Ok(found.unwrap_or_else(|| panic!("unexpected identity query: {asked:?}")))
    });
    host.handle::<Submit<Ownership>>(|_| Ok(view::testing::applied(Vec::new())));
    policy::items_are_kept(cx);
    let board = Party::Program("board".into());
    team_is(cx, "Team", Writers::Listed(vec![Party::Account(9), board]));
}

fn sits(cx: &mut TestAppContext, account: Option<u64>) {
    cx.host().stream::<HostSession>().send(Session {
        account,
        chain_id: CHAIN.into(),
        ..Session::default()
    });
    cx.run_until_parked();
}

fn opened() -> TestAppContext {
    let mut cx = TestAppContext::new();
    respond(&cx);
    cx.open::<Policies>();
    sits(&mut cx, Some(7));
    cx
}

fn goes(cx: &mut TestAppContext, route: &str) {
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
}

fn on_a_phone(cx: &mut TestAppContext) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
}

fn click(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

fn has(cx: &TestAppContext, texts: &[&str]) {
    for text in texts {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

fn words(node: &Node) -> String {
    let own = node.text().map(ToString::to_string).unwrap_or_default();
    let within = node.children().iter().map(words);
    within.fold(own, |all, more| all + &more)
}

fn last_link(cx: &TestAppContext) -> Option<String> {
    cx.host().visited(LinkPlace::Here).last().cloned()
}

#[test]
fn a_way_of_the_role_opens_its_page_and_any_other_says_that_it_leads_nowhere() {
    assert_eq!(Page::at(""), Some(Page::Mine));
    for page in [Page::Mine, Page::Team(4), Page::Policy(30)] {
        assert_eq!(Page::at(&page.way().join("/")), Some(page));
    }
    let mut cx = opened();
    cx.simulate_link_to_nothing("shelf/4");
    has(&cx, &["Your policies"]);
}

#[test]
fn a_page_a_link_opened_leads_to_the_readers_own_policies() {
    let mut cx = opened();
    on_a_phone(&mut cx);
    goes(&mut cx, "group/4");
    has(&cx, &["deployers"]);
    click(&mut cx, "policies/team-page-list");
    has(&cx, &["You, Ada and board"]);
}

#[test]
fn a_team_and_a_policy_are_not_named_by_their_number_while_they_are_read() {
    for (route, page, number, name) in [
        ("group/4", "policies/team-page", "Group #4", "deployers"),
        ("policy/30", "policies/policy-page", "Policy #30", "deploy"),
    ] {
        let mut cx = opened();
        cx.host().never::<Query<Ownership>>();
        goes(&mut cx, route);
        let heading = format!("{page}-heading");
        assert_eq!(words(cx.node(&heading)), "", "{route}");
        let aria = &cx.interactivity(&heading).aria;
        assert!(aria.busy, "{route}");
        assert_eq!(aria.label.as_deref(), Some(number));
        respond(&cx);
        cx.host().answer_held::<Query<Ownership>>();
        cx.run_until_parked();
        assert_eq!(words(cx.node(&heading)), name, "{route}");
    }
}
