//! Invites on a network that names no server to lead a device in: what it says before one is made, the
//! vote that names a server, and the usual page once that passed.
use super::*;
use std::cell::RefCell;
use std::rc::Rc;

use abi::reason::INVALID_INPUT;
use approvals_contract::Contract as Approvals;
use crosspond_contract::{Contract as Crosspond, Listed};
use halo_contract::{Contract as Halo, Coordinator, Coordinators};
use valset::{Asked, Motion, Open, PageResponse};
use view::host::Error;
use view::methods::{Description, DeviceInvite, InviteDevice, LinkVisit, ProgramDescribe};

const RELAY: &str = "relay.example.org:9100";
const ADA: u64 = 9;
const MAYA: u64 = 7;
const REQUEST: u64 = 41;
const NOBODY: &str = "No phone or computer can come in with an invite yet";
const ANYWAY: &str = "Make an invite anyway";
const USUAL: &str = "Invite a person or a device";
const ASK: &str = "meeting/ask/0";
const MAKE: &str = "settings/device-invite/button";

pub(super) fn server(at: &str) -> Coordinator {
    Coordinator {
        key: vec![0x74; 32],
        at: at.to_owned(),
    }
}

pub(super) fn names(cx: &TestAppContext, list: Vec<Coordinator>) {
    cx.host().handle::<Query<Halo>>(move |asked| match asked {
        halo_contract::Query::Coordinators => {
            Ok(halo_contract::Reply::Coordinators(Coordinators {
                sequence: 1,
                list: list.clone(),
            }))
        }
        asked => panic!("unexpected query: {asked:?}"),
    });
}

struct Net {
    linked: Vec<(&'static str, Option<Vec<Coordinator>>)>,
    asked: Vec<Asked>,
    asks: bool,
    asks_whom: u64,
}

type Held = Rc<RefCell<Net>>;

impl Net {
    fn linked(linked: Vec<(&'static str, Option<Vec<Coordinator>>)>) -> Self {
        Self {
            linked,
            asked: Vec::new(),
            asks: true,
            asks_whom: ADA,
        }
    }

    fn with_a_neighbour() -> Self {
        Self::linked(vec![("workshop", Some(vec![server(RELAY)]))])
    }
}

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 43,
        items,
        next: None,
    }
}

fn links(net: &Net, asked: crosspond_contract::Query) -> crosspond_contract::Reply {
    use crosspond_contract::{Query as Ask, Reply};
    match asked {
        Ask::Links { .. } => {
            let links = net.linked.iter().zip(0..).map(|((name, _), link)| Listed {
                link,
                network: [link as u8; 32],
                name: (*name).to_owned(),
                closed: false,
                refused: None,
                roles: Vec::new(),
            });
            Reply::Links {
                links: links.collect(),
                next: None,
            }
        }
        Ask::Meets { link } => {
            let (_, met) = &net.linked[link as usize];
            let list = met.clone();
            Reply::Meeting(list.map(|list| Coordinators { sequence: 1, list }))
        }
        asked => panic!("unexpected query: {asked:?}"),
    }
}

fn votes(net: &Net, asked: valset::Query) -> Result<valset::Reply, Error> {
    use valset::{Query as Ask, Reply};
    Ok(match asked {
        Ask::Membership { .. } => Reply::Membership(None),
        Ask::Waiting { .. } => Reply::Waiting {
            needed: 1,
            page: page(Vec::new()),
        },
        Ask::Asked { .. } if !net.asks => {
            return Err(Error::new(INVALID_INPUT, "valset: Query did not decode"));
        }
        Ask::Asked { .. } => Reply::Asked(page(net.asked.iter().map(Open::of).collect())),
        Ask::Validators => Reply::Validators(vec![vec![1; 32]]),
        asked => panic!("unexpected query: {asked:?}"),
    })
}

fn people(asked: identity::Query) -> identity::Reply {
    use identity::{Query as Ask, Reply};
    match asked {
        Ask::Get { number } => Reply::Account(Some(maya(number, "Laptop key"))),
        Ask::Managed { .. } => Reply::Accounts(identity::PageResponse {
            height: 43,
            items: Vec::new(),
            next: None,
        }),
        Ask::Invite { .. } => Reply::Number(Some(MAYA)),
        Ask::Invites { .. } => Reply::Invites(identity::PageResponse {
            height: 43,
            items: vec![vec![0x5a; 32]],
            next: None,
        }),
        Ask::Profile { number: MAYA } => Reply::Profile(Some(person(MAYA, "Maya"))),
        Ask::Profile { number: ADA } => Reply::Profile(Some(policies::ada())),
        Ask::Resolve { references } => Reply::Resolved(vec![Some(ADA); references.len()]),
        asked => known(&[], asked),
    }
}

fn answers(cx: &TestAppContext, held: &Held) {
    let host = cx.host();
    names(cx, Vec::new());
    let net = held.clone();
    host.handle::<Query<Crosspond>>(move |asked| Ok(links(&net.borrow(), asked)));
    let net = held.clone();
    host.handle::<Query<Valset>>(move |asked| votes(&net.borrow(), asked));
    host.handle::<Query<Identity>>(|asked| Ok(people(asked)));
    host.handle::<Query<Approvals>>(|_| Ok(approvals_contract::Reply::Choice(Some(REQUEST))));
    host.handle::<ProgramDescribe>(|_| Ok(Some(Description::default())));
    host.handle::<LinkVisit>(|_| Ok(()));
    host.handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    host.handle::<InviteDevice>(|_| {
        Ok(DeviceInvite {
            key: vec![0x6b; 32],
            text: "duck://#B7K2Q9".into(),
        })
    });
    let net = held.clone();
    host.handle::<Submit<Valset>>(move |op| {
        let valset::Op::Ask { motion, note } = op else {
            panic!("the page asks for a vote and casts none: {op:?}");
        };
        let mut net = net.borrow_mut();
        let waits_on = vec![net.asks_whom];
        net.asked.push(Asked {
            motion: Open::of(&motion),
            by: MAYA,
            note,
            waits_on,
            declined: Vec::new(),
        });
        Ok(view::testing::applied(Vec::new()))
    });
}

fn seated_on(net: Net) -> (TestAppContext, StreamSender<HostSession>, Held) {
    let mut cx = TestAppContext::new();
    let props = cx.host().stream::<HostSession>();
    respond(&cx);
    let held = Rc::new(RefCell::new(net));
    answers(&cx, &held);
    cx.set_global(Theme::light());
    cx.host().runs(&[crate::queries::HARNESS]);
    (cx, props, held)
}

fn opens(cx: &mut TestAppContext, props: &StreamSender<HostSession>) {
    cx.open::<Settings>();
    props.send(Session {
        signer: "abcd".into(),
        account: Some(MAYA),
        chain_id: "garage#0a1b2c3d".into(),
        endpoint: "http://127.0.0.1:19001".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    cx.simulate_click("settings/nav/invites");
    cx.run_until_parked();
}

fn invites_of(net: Net) -> (TestAppContext, Held) {
    let (mut cx, props, held) = seated_on(net);
    opens(&mut cx, &props);
    (cx, held)
}

fn click(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn reads(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

fn is_the_usual_page(cx: &TestAppContext) {
    reads(cx, &[USUAL]);
    for gone in [NOBODY, ANYWAY] {
        assert!(!cx.has_text(gone), "{gone}: {:?}", cx.texts());
    }
}

fn a_server_is_named(cx: &mut TestAppContext, held: &Held) {
    held.borrow_mut().asked.clear();
    names(cx, vec![server(RELAY)]);
    cx.host().landed();
    cx.run_until_parked();
}

fn asked(cx: &TestAppContext) -> Vec<(Motion, String)> {
    let ops = cx.host().requests::<Submit<Valset>>().into_iter();
    let asked = ops.map(|op| match op {
        valset::Op::Ask { motion, note } => (motion, note),
        op => panic!("the page asks for a vote and casts none: {op:?}"),
    });
    asked.collect()
}

fn names_at_halo(op: halo_contract::Op) -> Motion {
    Motion::Role {
        role: abi::role::HALO.to_owned(),
        op: abi::encode(&op),
    }
}

fn adds(at: &str) -> Motion {
    names_at_halo(halo_contract::Op::ChangeCoordinators {
        add: vec![server(at)],
        remove: Vec::new(),
    })
}

#[test]
fn an_invite_that_leads_nobody_in_is_said_before_it_is_made() {
    let (mut cx, _) = invites_of(Net::with_a_neighbour());
    let says = |cx: &TestAppContext| {
        reads(
            cx,
            &[
                NOBODY,
                "An invite leads a device here through a small server that introduces it to one of garage's computers. garage names no such server, so an invite made now brings nobody in, at home or away.",
                "Use the server workshop uses",
                RELAY,
                &vote_view::ui::STARTING,
                ANYWAY,
                "It works only on a device that already opened garage by its address.",
                "These bring nobody in either. Withdraw them, and make new ones once a server is named.",
            ],
        );
        assert!(!cx.has_text(USUAL), "{:?}", cx.texts());
    };
    says(&cx);
    phone::on_phone(&mut cx);
    cx.run_until_parked();
    says(&cx);
}

#[test]
fn a_press_has_the_validators_asked_and_the_page_turns_once_the_vote_passed() {
    let (mut cx, held) = invites_of(Net::with_a_neighbour());
    click(&mut cx, ASK);
    let sent = asked(&cx);
    let [(motion, note)] = sent.as_slice() else {
        panic!("one vote is asked for: {sent:?}");
    };
    assert_eq!(motion, &adds(RELAY));
    let brings = "New phones and computers can come in with an invite, at home or away.\n";
    assert!(note.starts_with(brings), "{note}");
    let through = "through relay.example.org:9100, which workshop uses too.";
    assert!(note.contains(through), "{note}");
    reads(
        &cx,
        &[
            NOBODY,
            "Use the server workshop uses",
            RELAY,
            "0 of 1 agreed",
            "It happens by itself once enough validators agree.",
        ],
    );
    assert_eq!(cx.heard(), ["The validators are asked for the server"]);
    assert!(cx.find(ASK).is_none(), "{:?}", cx.texts());
    a_server_is_named(&mut cx, &held);
    is_the_usual_page(&cx);
}

#[test]
fn a_vote_that_waits_for_the_reader_leads_to_their_request() {
    let (mut cx, _) = invites_of(Net {
        asks_whom: MAYA,
        ..Net::with_a_neighbour()
    });
    click(&mut cx, ASK);
    reads(&cx, &[&vote_view::ui::YOURS]);
    let vote = vote_view::open::id(&abi::encode(&adds(RELAY)));
    for (open, leads_to) in [
        (
            format!("vote-approve-{vote}"),
            format!("approvals/{REQUEST}"),
        ),
        (format!("vote-see-{vote}"), format!("valset/vote/{vote}")),
    ] {
        click(&mut cx, &open);
        let visits = cx.host().requests::<LinkVisit>();
        let link = &visits.last().expect("a link was opened").link;
        assert!(link.ends_with(&leads_to), "{link}");
    }
}

#[test]
fn a_vote_for_another_server_shows_that_one_beside_what_the_links_offer() {
    let net = Net::with_a_neighbour();
    let other = Asked {
        motion: Open::of(&adds("other.example.org:9100")),
        by: ADA,
        note: String::new(),
        waits_on: vec![ADA],
        declined: Vec::new(),
    };
    let (cx, _) = invites_of(Net {
        asked: vec![other],
        ..net
    });
    reads(
        &cx,
        &[
            "Use this server",
            "other.example.org:9100",
            "0 of 1 agreed",
            "Use the server workshop uses",
            RELAY,
        ],
    );
    assert!(cx.find("meeting/ask/1").is_some(), "{:?}", cx.texts());
}

#[test]
fn an_invite_made_before_a_server_was_named_gives_way_to_a_word_to_make_another() {
    let (mut cx, held) = invites_of(Net::with_a_neighbour());
    click(&mut cx, MAKE);
    let has_code = |cx: &TestAppContext| cx.find("settings/device-invite/code").is_some();
    assert!(has_code(&cx), "{:?}", cx.texts());
    a_server_is_named(&mut cx, &held);
    is_the_usual_page(&cx);
    reads(
        &cx,
        &[
            "This invite brings nobody in",
            "It was made before garage named a server. Make another one now.",
        ],
    );
    assert!(!has_code(&cx));
    click(&mut cx, MAKE);
    assert!(has_code(&cx), "{:?}", cx.texts());
    assert!(!cx.has_text("This invite brings nobody in"));
}

#[test]
fn a_network_whose_links_prove_no_server_says_who_can_name_one() {
    let linked = vec![("workshop", None), ("attic", Some(Vec::new()))];
    for net in [Net::linked(Vec::new()), Net::linked(linked)] {
        let (cx, _) = invites_of(net);
        reads(&cx, &[NOBODY, "Name a server", ANYWAY]);
        assert!(cx.find(ASK).is_none(), "{:?}", cx.texts());
    }
    let (mut cx, props, _) = seated_on(Net::with_a_neighbour());
    let unknown = abi::reason::UNKNOWN_PROGRAM;
    cx.host()
        .refuse::<Query<Crosspond>>(unknown, crosspond_contract::PROGRAM);
    opens(&mut cx, &props);
    reads(&cx, &[NOBODY, "Name a server"]);
}

#[test]
fn a_halo_from_before_the_question_shows_the_usual_page() {
    let (mut cx, props, _) = seated_on(Net::with_a_neighbour());
    cx.host()
        .refuse::<Query<Halo>>(INVALID_INPUT, "halo: Query did not decode");
    opens(&mut cx, &props);
    is_the_usual_page(&cx);
}

#[test]
fn a_halo_from_before_the_op_that_adds_one_is_named_the_whole_list() {
    let (mut cx, props, _) = seated_on(Net::with_a_neighbour());
    cx.host().handle::<ProgramDescribe>(|_| Ok(None));
    opens(&mut cx, &props);
    click(&mut cx, ASK);
    let list = vec![server(RELAY)];
    let whole = names_at_halo(halo_contract::Op::Coordinators { list });
    let sent = asked(&cx);
    let motions: Vec<&Motion> = sent.iter().map(|(motion, _)| motion).collect();
    assert_eq!(motions, [&whole]);
}

#[test]
fn a_valset_that_asks_nobody_yet_offers_no_press() {
    let (cx, _) = invites_of(Net {
        asks: false,
        ..Net::with_a_neighbour()
    });
    reads(
        &cx,
        &[
            "Use the server workshop uses",
            "The validators can't be asked for it from here yet. Update this network in Software first.",
        ],
    );
    assert!(cx.find(ASK).is_none(), "{:?}", cx.texts());
}

#[test]
fn a_refused_vote_is_said_and_can_be_asked_for_again() {
    let (mut cx, _) = invites_of(Net::with_a_neighbour());
    cx.host()
        .refuse::<Submit<Valset>>("wrong_state", "This change is voted on already.");
    click(&mut cx, ASK);
    let said = cx.find("meeting/ask/refused").is_some();
    assert!(said, "{:?}", cx.texts());
    let press = &cx.interactivity(ASK).aria;
    assert!(!press.busy & (press.disabled != Some(true)));
}

#[test]
fn an_unread_answer_is_said_over_the_usual_row_and_read_again() {
    let (mut cx, props, _) = seated_on(Net::with_a_neighbour());
    cx.host()
        .refuse::<Query<Halo>>("unavailable", "Halo did not answer.");
    opens(&mut cx, &props);
    reads(&cx, &["Halo did not answer.", USUAL]);
    names(&cx, Vec::new());
    click(&mut cx, "meeting-retry");
    reads(&cx, &[NOBODY]);
    assert!(!cx.has_text("Halo did not answer."), "{:?}", cx.texts());
}

const UNREAD: &str = "It did not answer.";

fn links_are_away(cx: &TestAppContext, _: &Held) {
    cx.host().refuse::<Query<Crosspond>>("unavailable", UNREAD);
}

fn votes_are_away(cx: &TestAppContext, held: &Held) {
    let net = held.clone();
    cx.host().handle::<Query<Valset>>(move |asked| match asked {
        valset::Query::Waiting { .. } => Err(Error::new("unavailable", UNREAD)),
        asked => votes(&net.borrow(), asked),
    });
}

#[test]
fn what_could_be_named_left_unread_takes_nothing_from_what_halo_said() {
    let away: [fn(&TestAppContext, &Held); 2] = [links_are_away, votes_are_away];
    for goes_away in away {
        let (mut cx, props, held) = seated_on(Net::with_a_neighbour());
        goes_away(&cx, &held);
        opens(&mut cx, &props);
        reads(&cx, &[NOBODY, UNREAD, ANYWAY]);
        for unsaid in ["Name a server", USUAL] {
            assert!(!cx.has_text(unsaid), "{unsaid}: {:?}", cx.texts());
        }
        answers(&cx, &held);
        click(&mut cx, "meeting/choices-retry");
        reads(&cx, &[NOBODY, "Use the server workshop uses"]);
        assert!(!cx.has_text(UNREAD), "{:?}", cx.texts());
        assert!(cx.find(ASK).is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn an_invite_made_while_the_links_are_away_is_known_to_bring_nobody_in() {
    let (mut cx, props, held) = seated_on(Net::with_a_neighbour());
    links_are_away(&cx, &held);
    opens(&mut cx, &props);
    click(&mut cx, MAKE);
    a_server_is_named(&mut cx, &held);
    is_the_usual_page(&cx);
    reads(&cx, &["This invite brings nobody in"]);
    assert!(!cx.has_text(UNREAD), "{:?}", cx.texts());
}
