//! Where a device meets the network from elsewhere: the servers it names or could name, and its own link, each changed by
//! a vote.
use std::cell::RefCell;
use std::rc::Rc;

use abi::carrier::valset::FOUND_BY_LINK;
use crosspond_role::{Contract as Crosspond, Listed, Query as Links, Reply as Linked};
use halo_contract::{Contract as Halo, Coordinator, Coordinators, Op, Query as Asked, Reply};
use setting_view::testing::{self, Held, Votes, has_none, passes, press, reads, seated};
use validators_role::{
    BROWSERS_BY_ADDRESS, Later, Motion, Query as Members, QueryPolicy, Settings,
};
use view::methods::{HostBefore, HostRoute, HostSession, Lead, Session};

use super::*;

const RELAY: &str = "relay.example.org:9100";
const TURN: &str = "nodes-link-turn";
const ASK: &str = "nodes-server-0-ask";
const ONLY_HERE: &str =
    "duck://wasabi-725bcad1 opens this network only on a device that has been here before.";

type Shared = Rc<RefCell<Net>>;

struct Net {
    servers: Vec<Coordinator>,
    /// The servers it is found by its link through.
    chosen: Vec<Vec<u8>>,
    /// Whether a server has taken it from a validator.
    is_taken: bool,
    queries: QueryPolicy,
    linked: Vec<(&'static str, Vec<Coordinator>)>,
    says: Vec<&'static str>,
}

impl Net {
    fn with_no_server() -> Self {
        Self {
            servers: Vec::new(),
            chosen: Vec::new(),
            is_taken: false,
            queries: QueryPolicy::Open,
            linked: Vec::new(),
            says: Vec::new(),
        }
    }

    fn with_a_server() -> Self {
        Self {
            servers: vec![relay()],
            ..Self::with_no_server()
        }
    }

    fn found_by_its_link() -> Self {
        Self {
            chosen: vec![relay().key],
            is_taken: true,
            ..Self::with_a_server()
        }
    }

    fn halo(&self, query: Asked) -> Reply {
        match query {
            Asked::Coordinators => Reply::Coordinators(met(&self.servers)),
            Asked::OpensByLink => Reply::OpensByLink(self.chosen.clone()),
            query => none_of(query),
        }
    }

    fn links(&self, query: Links) -> Linked {
        match query {
            Links::Links { .. } => {
                let links = self.linked.iter().zip(0..).map(|((name, _), link)| Listed {
                    link,
                    network: [link as u8; 32],
                    name: (*name).to_owned(),
                    closed: false,
                    refused: None,
                    roles: Vec::new(),
                });
                Linked::Links {
                    links: links.collect(),
                    next: None,
                }
            }
            Links::Meets { link } => {
                let (_, servers) = &self.linked[link as usize];
                Linked::Meeting(Some(met(servers)))
            }
            other => panic!("unexpected query: {other:?}"),
        }
    }

    fn members(&self, votes: &Votes, query: Members) -> validators_role::Reply {
        match query {
            Members::Computers { .. } => {
                let mut validator = computer(&testing::key(0), None, Role::Validator);
                let taken = self.is_taken.then_some(FOUND_BY_LINK);
                let says = self.says.iter().copied().chain(taken);
                validator.speaks = says.map(str::to_owned).collect();
                computers_of(&[validator])
            }
            Members::Settings { .. } => validators_role::Reply::Settings(Open::of(&Settings {
                queries: self.queries,
                limits: None,
                next_limits: None,
                block_time: None,
                next_block_time: None,
                start: None,
                web: None,
                protocol: None,
                core: None,
                turns: None,
                decisions: None,
                ended: Later(None),
            })),
            query => votes.validators(&query),
        }
    }
}

fn relay() -> Coordinator {
    Coordinator {
        key: vec![0x74; 32],
        at: RELAY.to_owned(),
    }
}

fn met(servers: &[Coordinator]) -> Coordinators {
    Coordinators {
        sequence: 1,
        list: servers.to_vec(),
    }
}

/// Nodes on `net`, read by whoever is its one validator.
fn nodes_on(net: Net) -> (TestAppContext, Shared, Held) {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let held = testing::answers(&cx, Votes::alone());
    let net = Rc::new(RefCell::new(net));
    let (halo, links) = (net.clone(), net.clone());
    let (members, votes, people) = (net.clone(), held.clone(), held.clone());
    let host = cx.host();
    host.handle::<Query<identity_role::Contract>>(move |query| match query {
        identity_role::Query::Find { .. } | identity_role::Query::Guards { .. } => {
            Ok(identity_role::mock::found(&[], &query).expect("nobody is found, nor a guard"))
        }
        query => Ok(people.borrow().identity(&query)),
    });
    host.handle::<Query<Halo>>(move |query| Ok(halo.borrow().halo(query)));
    host.handle::<Query<Crosspond>>(move |query| Ok(links.borrow().links(query)));
    host.handle::<Query<Validators>>(move |query| {
        Ok(members.borrow().members(&votes.borrow(), query))
    });
    cx.open::<Nodes>();
    seated(&mut cx, &held);
    (cx, net, held)
}

fn opened(net: Net) -> (TestAppContext, Shared, Held) {
    let (mut cx, net, held) = nodes_on(net);
    cx.host().stream::<HostRoute>().send("meet".into());
    cx.run_until_parked();
    (cx, net, held)
}

fn turned(through: Vec<Vec<u8>>) -> Motion {
    crate::hosting::motion(&Op::OpenByLink { through })
}

#[test]
fn the_servers_it_names_stand_with_what_they_do() {
    let (cx, ..) = opened(Net::with_a_server());
    reads(&cx, &["Servers its computers meet at", RELAY]);
    has_none(&cx, &["meeting/elsewhere", "nodes-no-server", ASK]);
}

#[test]
fn the_server_a_linked_network_uses_is_asked_for_and_stands_once_the_vote_passed() {
    let linked = vec![("cellar", Vec::new()), ("attic", vec![relay()])];
    let (mut cx, net, held) = opened(Net {
        linked,
        ..Net::with_no_server()
    });
    reads(
        &cx,
        &["From anywhere else", "Use the server attic uses", RELAY],
    );
    press(&mut cx, ASK);
    let names = crate::hosting::motion(&Op::ChangeCoordinators {
        add: vec![relay()],
        remove: Vec::new(),
    });
    assert_eq!(testing::asked(&cx), std::slice::from_ref(&names));
    reads(&cx, &["Use the server attic uses", "0 of 1 approved"]);
    has_none(&cx, &[ASK]);
    passes(&mut cx, &held, &names, || {
        net.borrow_mut().servers.push(relay())
    });
    reads(&cx, &["Servers its computers meet at", RELAY]);
    has_none(&cx, &["meeting/elsewhere", "nodes-server-0"]);
}

#[test]
fn where_no_linked_network_uses_a_server_it_says_how_one_is_named() {
    let (cx, ..) = opened(Net::with_no_server());
    let nobody = "No network linked to this one is known to use one.";
    assert!(shows(&cx, nobody), "{:?}", cx.texts());
    let needs = "A link is looked up at a server that introduces devices to each other, and this network names none.";
    reads(&cx, &[needs]);
    has_none(&cx, &[ASK, TURN, "nodes-link-told"]);
}

#[test]
fn the_networks_link_is_turned_on_and_off_again_by_a_vote_each() {
    let (mut cx, net, held) = opened(Net {
        queries: QueryPolicy::Closed,
        ..Net::with_a_server()
    });
    let told = design::agreed_to_with_a_short_link(&[RELAY.to_owned()], true);
    let told: Vec<&str> = told.iter().map(String::as_str).collect();
    reads(&cx, &[ONLY_HERE, "Ask to turn it on"]);
    reads(&cx, &told);
    press(&mut cx, TURN);
    let on = turned(vec![relay().key]);
    assert_eq!(testing::asked(&cx), std::slice::from_ref(&on));
    reads(&cx, &["Network link: On", "0 of 1 approved"]);
    has_none(&cx, &[TURN]);
    passes(&mut cx, &held, &on, || {
        *net.borrow_mut() = Net {
            queries: QueryPolicy::Closed,
            ..Net::found_by_its_link()
        }
    });
    let anywhere = "duck://wasabi-725bcad1 opens this network from anywhere. Members get in at once, a new phone is added from another device, and newcomers need an invite.";
    reads(&cx, &[anywhere, "Ask to turn it off"]);
    reads(&cx, &told);
    press(&mut cx, TURN);
    let off = turned(Vec::new());
    assert_eq!(testing::asked(&cx), [on, off.clone()]);
    passes(&mut cx, &held, &off, || net.borrow_mut().chosen.clear());
    reads(&cx, &[ONLY_HERE]);
}

#[test]
fn where_the_computers_tell_no_browser_where_they_are_nobody_reads_that_they_do() {
    let address = "While it is on, whoever opens a public link to a page or a file here can see the internet address of the computer this network runs on. That includes links made before.";
    for (says, is_told) in [
        (Vec::new(), true),
        (vec!["stated-frames"], true),
        (vec![BROWSERS_BY_ADDRESS, "stated-frames"], false),
    ] {
        let (cx, ..) = opened(Net {
            says: says.clone(),
            ..Net::with_a_server()
        });
        reads(&cx, &["Ask to turn it on"]);
        assert_eq!(shows(&cx, address), is_told, "{says:?}");
    }
}

#[test]
fn where_anyone_may_make_an_account_the_link_asks_newcomers_for_no_invite() {
    let (cx, ..) = opened(Net::found_by_its_link());
    let anyone = "duck://wasabi-725bcad1 opens this network from anywhere. Members get in at once, a new phone is added from another device, and anyone new can make an account.";
    reads(&cx, &[anyone]);
}

#[test]
fn a_link_the_readers_app_does_not_find_the_network_by_is_not_said_to_open_it() {
    let (mut cx, _, held) = opened(Net::found_by_its_link());
    let mut app_says = |lead| {
        cx.host().stream::<HostSession>().send(Session {
            connected: true,
            chain_id: "wasabi#725bcad1".into(),
            signer: "ab".into(),
            account: held.borrow().account,
            lead: Some(lead),
            ..Session::default()
        });
        cx.run_until_parked();
        let opens = shows(
            &cx,
            "duck://wasabi-725bcad1 opens this network from anywhere.",
        );
        let elsewhere = shows(
            &cx,
            "duck://wasabi-725bcad1 is kept at relay.example.org:9100.",
        );
        (opens, elsewhere)
    };
    let link = Lead::Link("duck://wasabi-725bcad1".to_owned());
    assert_eq!(app_says(link), (true, false));
    assert_eq!(app_says(Lead::Nothing), (false, true));
    let address = Lead::Address("https://wasabi.example.org".to_owned());
    assert_eq!(app_says(address), (false, true));
}

#[test]
fn a_link_no_server_has_taken_yet_says_what_it_waits_for() {
    let (cx, ..) = opened(Net {
        is_taken: false,
        ..Net::found_by_its_link()
    });
    let waits = "It is on, but no server has this network yet.";
    assert!(shows(&cx, waits), "{:?}", cx.texts());
    reads(&cx, &["Open Software", "Ask to turn it off"]);
}

#[test]
fn on_a_phone_back_leads_from_there_to_the_network_and_from_the_network_to_the_list() {
    let (mut cx, ..) = nodes_on(Net::with_a_server());
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.host().stream::<HostBefore>().send(false);
    cx.run_until_parked();
    press(&mut cx, "nodes-network");
    press(&mut cx, "nodes-network-meet");
    assert!(cx.find("nodes-meet").is_some(), "{:?}", cx.texts());
    assert!(cx.find("nodes-picked-caption").is_none());
    let off = title_off_back(&cx);
    assert!(off < 2., "{off}");
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("nodes-network-pane").is_some(), "{:?}", cx.texts());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("nodes-page").is_some(), "{:?}", cx.texts());
}

#[test]
fn the_page_fits_a_phone_360_390_and_430_wide() {
    let linked = vec![("attic", vec![relay()])];
    let could_name = Net {
        linked,
        ..Net::with_no_server()
    };
    for (net, stands) in [(could_name, ASK), (Net::with_a_server(), TURN)] {
        let (mut cx, ..) = opened(net);
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.host().stream::<HostBefore>().send(false);
        cx.run_until_parked();
        view::testing::sweep(&mut cx, |cx| {
            assert!(cx.find(stands).is_some(), "{stands}: {:?}", cx.texts());
        });
    }
}
