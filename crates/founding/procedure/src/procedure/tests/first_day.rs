//! What a new network opens with, read off a desk that keeps what the founding made: each page, each
//! place in the Workspace and the request, and each screen held to the program it asks.

use std::collections::BTreeSet;

use abi::open::Open;
use approvals_contract as approvals;
use crosspond_contract::RoleFrom;
use crosspond_contract::offered::{CHANNEL, MESSAGES, Offered, Stands};
use hierarchy_contract::{self as hierarchy, Child, Parent, Placed, Spot};
use json_render_spec::{Spec, check, misfit, pointer, read_whole};
use pages_contract as pages;
use serde_json::{Value, json};
use starting_team::ONBOARDING;
use store::things::{LinkThings, Thing};
use store::{PageResponse, PageRows};

use super::super::first_day::UPDATES;
use super::*;

pub(super) const HOME: [u8; 32] = [6; 32];
const CHAIN: &str = "pond-06060606";

const SET_UP: &str = "Set up pond";
const TALKING: &str = "Talking to another workspace";
const RECEIVING: &str = "Turning on automatic updates";
/// The line of the list about phone notices.
const PHONE: &str = "Get notifications on your phone";

#[derive(Clone, Default)]
pub(super) struct Desk {
    pages: Vec<(u64, String, String)>,
    /// Each folder by its place here, with what it is for.
    folders: Vec<(String, String)>,
    /// What stands at the top, in order.
    top: Vec<Child>,
    in_folders: Vec<(String, String)>,
    requests: Vec<approvals::Approval>,
    unfollowed: Vec<String>,
}

fn whole<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 0,
        items,
        next: None,
    }
}

impl Desk {
    pub(super) fn is_bare(&self) -> bool {
        self.pages.is_empty() & self.folders.is_empty() & self.top.is_empty()
    }

    pub(super) fn within(&self, folder: &str) -> Vec<String> {
        let held = self.in_folders.iter().filter(|(named, _)| named == folder);
        held.map(|(_, address)| address.clone()).collect()
    }

    fn page(&self, title: &str) -> (u64, &str) {
        let mut pages = self.pages.iter();
        let page = pages.find(|(_, titled, _)| titled == title);
        let (number, _, text) = page.unwrap_or_else(|| panic!("no page is called {title}"));
        (*number, text)
    }

    pub(super) fn answers(&self, program: &str, query: &[u8]) -> Vec<u8> {
        match program {
            pages::PROGRAM => {
                let pages::Query::LinkThings(LinkThings { paths, .. }) = decoded(query) else {
                    panic!("pages is asked for its list alone");
                };
                let thing = |path: &Vec<String>| {
                    let number: u64 = path[0].parse().ok()?;
                    let mut pages = self.pages.iter();
                    let (_, title, _) = pages.find(|(page, ..)| *page == number)?;
                    Some(Open::from(Thing::named(path.clone(), title)))
                };
                let named = paths.into_iter().map(|path| (path.clone(), thing(&path)));
                abi::encode(&pages::Reply::LinkThings(PageRows {
                    items: named.collect(),
                    next: None,
                }))
            }
            hierarchy::PROGRAM => {
                let hierarchy::Query::Level {
                    parent: Parent::Top,
                    ..
                } = decoded(query)
                else {
                    panic!("the founding reads the top of the Workspace alone");
                };
                let folders = (1u64..).zip(&self.folders);
                let held = folders.map(|(id, (name, description))| {
                    Placed::Folder(hierarchy::Folder {
                        id,
                        name: name.clone(),
                        description: description.clone(),
                        parent: None,
                        position: vec![id as u8],
                        changed: hierarchy::Stamp {
                            by: FOUNDER_ACCOUNT,
                            height: 1,
                        },
                    })
                });
                abi::encode(&hierarchy::Reply::Level(whole(held.collect())))
            }
            _ => {
                let approvals::Query::Asked { by, .. } = decoded(query) else {
                    panic!("the founding looks for what its founder asked");
                };
                assert_eq!(by, FOUNDER_ACCOUNT);
                abi::encode(&approvals::Reply::Approvals(whole(self.requests.clone())))
            }
        }
    }

    pub(super) fn takes(&mut self, program: &str, op: &[u8]) -> Vec<u8> {
        match program {
            pages::PROGRAM => {
                self.written(decoded(op));
                Vec::new()
            }
            hierarchy::PROGRAM => self.placed(decoded(op)),
            _ => {
                let approvals::Op::AskFrom {
                    target,
                    why,
                    signers,
                    from,
                } = decoded(op)
                else {
                    panic!("each request says what it came from");
                };
                assert_eq!(signers, [FOUNDER_ACCOUNT]);
                assert!(from.starts_with(&format!("duck://{CHAIN}/")), "{from}");
                let n = 1 + self.requests.len() as u64;
                self.requests.push(approvals::Approval {
                    n,
                    asker: FOUNDER_ACCOUNT,
                    target,
                    why,
                    signers,
                    height: 1,
                    state: approvals::State::Open,
                    answers: Vec::new(),
                });
                abi::encode(&n)
            }
        }
    }

    pub(super) fn unfollowed(&mut self, page: conversations::Resource) {
        assert_eq!(
            (page.program.as_str(), page.kind.as_str()),
            (pages::PROGRAM, "page")
        );
        let mut made = self.pages.iter();
        assert!(made.any(|(number, ..)| number.to_string() == page.id));
        self.unfollowed.push(page.id);
    }

    fn written(&mut self, op: pages::Op) {
        match op {
            pages::Op::CreatePage {
                page,
                place: pages::Place::Shared,
                parent: None,
                title,
            } => {
                let is_new = self.pages.iter().all(|(held, ..)| *held != page);
                assert!(is_new, "{title} is made once");
                self.pages.push((page, title, String::new()));
            }
            pages::Op::WriteMarkdown { page, text, .. } => {
                let mut pages = self.pages.iter_mut();
                let (_, _, held) = pages.find(|(held, ..)| *held == page).unwrap();
                assert!(held.is_empty(), "a page is written in one piece");
                *held = text;
            }
            other => panic!("unexpected pages op {other:?}"),
        }
    }

    fn placed(&mut self, op: hierarchy::Op) -> Vec<u8> {
        match op {
            hierarchy::Op::CreateFolder {
                name,
                description,
                parent: None,
                spot: Spot::Last,
            } => {
                assert!(self.folders.iter().all(|(held, _)| *held != name));
                self.folders.push((name, description));
                let id = self.folders.len() as u64;
                self.top.push(Child::Folder(id));
                return abi::encode(&id);
            }
            hierarchy::Op::FileByPath { address, folders } => {
                let [folder] = folders.as_slice() else {
                    panic!("{address} goes into one folder, not {folders:?}");
                };
                let stands = self.folders.iter().any(|(held, _)| held == folder);
                assert!(stands, "{folder} is made first, so it says what it is for");
                self.in_folders.push((folder.clone(), address));
            }
            hierarchy::Op::File { filings } => {
                for filing in filings {
                    match (filing.parent, filing.spot) {
                        (Parent::Top, Spot::First) => {
                            self.top.insert(0, Child::Entry(filing.address));
                        }
                        other => panic!("{} is filed at {other:?}", filing.address),
                    }
                }
            }
            other => panic!("unexpected hierarchy op {other:?}"),
        }
        Vec::new()
    }
}

fn founded(language: &'static str, recommended: Option<Recommended>) -> Fake {
    let fake = Fake {
        language,
        ..Fake::default()
    };
    recommending(recommended, &fake, new()).unwrap();
    fake
}

fn screens(text: &str) -> Vec<String> {
    let after = text.split("```json-render\n").skip(1);
    after
        .map(|rest| rest.split("\n```").next().unwrap().to_owned())
        .collect()
}

fn spec(screen: &str) -> Spec {
    let wrong = check(screen);
    assert!(wrong.is_empty(), "{wrong:?} in {screen}");
    read_whole(screen).unwrap()
}

/// Each op a press sends, under what the card over it asks first.
fn sent_by(spec: &Spec) -> Vec<(String, String, Value)> {
    let actions = spec.elements.values().flat_map(|element| &element.on);
    let actions = actions.flat_map(|(_, actions)| actions);
    actions
        .map(|action| {
            let confirm = &action["confirm"];
            assert!(confirm["message"].is_string());
            let asked = confirm["title"].as_str().unwrap().to_owned();
            let params = &action["params"];
            let program = params["program"].as_str().unwrap().to_owned();
            (asked, program, params["op"].clone())
        })
        .collect()
}

#[test]
fn the_link_to_add_an_account_opens_the_tab_only_where_the_channel_has_it() {
    for (older, destination) in [(false, "harness/accounts"), (true, "model")] {
        let fake = Fake {
            language: "en",
            has_an_older_agents_page: older,
            ..Fake::default()
        };
        recommending(None, &fake, new()).unwrap();
        let desk = &fake.chain.borrow().desk;
        let (_, list) = desk.page(SET_UP);
        let link = format!("duck://{CHAIN}/@ducktape-industries/{destination}");
        assert!(list.contains(&link), "{link}");
    }
}

#[test]
fn a_founder_finds_the_list_first_then_the_rooms_and_the_tutorials() {
    let fake = founded("en", Some(RECOMMENDED));
    let desk = &fake.chain.borrow().desk;
    let [set_up, tutorials] = left_to_begin_with();
    let (list, _) = desk.page(&set_up);
    let first = Child::Entry(format!("@{}/{list}", pages::PROGRAM));
    assert_eq!(desk.top, [first, Child::Folder(1), Child::Folder(2)]);
    let folders: Vec<&str> = desk.folders.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(folders, [ONBOARDING.folder, tutorials.as_str()]);
    assert!(desk.folders.iter().all(|(_, about)| !about.is_empty()));
    let others = desk.pages.iter().filter(|(number, ..)| *number != list);
    let others = others.map(|(number, ..)| format!("@{}/{number}", pages::PROGRAM));
    assert_eq!(desk.within(&tutorials), others.collect::<Vec<_>>());
    let titles = desk.pages.iter().map(|(_, title, _)| title.as_str());
    assert_eq!(
        titles.collect::<Vec<_>>(),
        [
            SET_UP,
            "Your first task",
            "Track tasks across the workspace",
            "Letting agents work on your computer and sandboxes",
            "Add people",
            "Add and manage agents",
            TALKING,
            RECEIVING,
            "Setting up other AI providers",
        ]
    );
    let numbers: BTreeSet<u64> = desk.pages.iter().map(|(number, ..)| *number).collect();
    let read_whole_by_json = numbers.iter().all(|number| *number < 1 << 53);
    assert!(read_whole_by_json & (numbers.len() == desk.pages.len()));
}

#[test]
fn a_founders_desk_begins_with_the_list_and_no_tutorial() {
    let fake = founded("en", None);
    let desk = &fake.chain.borrow().desk;
    let [set_up, _] = left_to_begin_with();
    let (list, _) = desk.page(&set_up);
    let tutorials = desk.pages.iter().filter(|(number, ..)| *number != list);
    let tutorials: Vec<String> = tutorials.map(|(number, ..)| number.to_string()).collect();
    assert_eq!(desk.unfollowed, tutorials);
}

#[test]
fn every_screen_asks_and_sends_what_its_program_reads() {
    for language in ["en", "ko"] {
        let fake = founded(language, Some(RECOMMENDED));
        let desk = &fake.chain.borrow().desk;
        for (_, title, text) in &desk.pages {
            for screen in screens(text) {
                let spec = spec(&screen);
                for (path, question) in &spec.queries {
                    let question = question.as_ref().unwrap();
                    let interface = interface(&question.program);
                    let wrong = misfit(&spec, path, question, &interface, None);
                    assert_eq!(wrong, None, "{title}, {path}");
                }
                for (_, program, op) in sent_by(&spec) {
                    let written = interface(&program).encode_op(&op);
                    assert!(written.is_ok(), "{title}: {written:?} of {op}");
                }
            }
        }
    }
}

#[test]
fn each_request_is_an_op_its_program_reads_and_says_first_what_changes() {
    let fake = founded("en", Some(RECOMMENDED));
    let desk = &fake.chain.borrow().desk;
    let mut asked: Vec<(String, Vec<u8>)> = Vec::new();
    for request in &desk.requests {
        assert!(request.why.lines().count() > 1, "{}", request.why);
        match &request.target {
            approvals::Target::Ops(ops) => {
                asked.extend(
                    ops.iter()
                        .map(|op| (op.program.clone(), op.payload.clone())),
                );
            }
            other => panic!("the founding asks for {other:?}"),
        }
    }
    for (program, op) in asked {
        let read = interface(&program).decode_op(&op);
        assert!(read.is_ok(), "{program}: {read:?}");
    }
    let (_, page) = desk.page(SET_UP);
    for request in &desk.requests {
        let link = format!("duck://{CHAIN}/@{}/{}", approvals::PROGRAM, request.n);
        assert!(page.contains(&link), "{link}");
    }
    assert_eq!(desk.requests.len(), 1);
}

/// A picture stands in files under the name its page asks for, and none stands there unasked.
#[test]
fn each_picture_a_page_shows_is_left_in_files() {
    let fake = founded("en", None);
    let chain = fake.chain.borrow();
    let shown = chain.desk.pages.iter().flat_map(|(_, _, text)| {
        let lines = text.lines().filter(|line| line.starts_with("!["));
        lines.map(|line| {
            let (words, path) = line[2..].split_once("](").unwrap();
            assert!(!words.is_empty(), "{line} tells nobody what it shows");
            path.strip_suffix(')').unwrap()
        })
    });
    let shown: BTreeSet<&str> = shown.collect();
    let left = chain.written.iter().map(String::as_str);
    let left = left.filter(|path| path.starts_with("/shared/tutorials/"));
    assert!(!shown.is_empty());
    assert_eq!(shown, left.collect());
}

fn without(missing: &str) -> Fake {
    let founded = super::super::pack::FOUNDED.iter().copied();
    Fake {
        running: Some(founded.filter(|id| *id != missing).collect()),
        ..Fake::default()
    }
}

fn names_nobody_to_link_with(fake: &Fake) {
    let desk = &fake.chain.borrow().desk;
    let (_, list) = desk.page(SET_UP);
    assert_eq!(
        screens(list).len(),
        2,
        "the list and the way to put it away"
    );
    assert!(!list.contains("##") & !list.contains("crosspond") & !list.contains(PHONE));
    for title in [RECEIVING, TALKING] {
        let (_, text) = desk.page(title);
        let pressed = screens(text).len() + alone(text).len();
        assert_eq!(pressed, 0, "{title} has nothing to press");
    }
    assert!(desk.requests.is_empty());
}

#[test]
fn where_nobody_is_recommended_the_pages_explain_and_press_nothing() {
    let fake = founded("en", None);
    names_nobody_to_link_with(&fake);
    let desk = &fake.chain.borrow().desk;
    let (_, receiving) = desk.page(RECEIVING);
    let only_way = "After updating Ducktape on the computer running";
    assert!(receiving.contains(only_way), "versions come with Ducktape");
}

#[test]
fn a_network_that_runs_less_than_updates_take_is_offered_no_switch() {
    for missing in [egress_contract::PROGRAM, release::PROGRAM] {
        let fake = without(missing);
        recommending(Some(RECOMMENDED), &fake, new()).unwrap();
        names_nobody_to_link_with(&fake);
    }
}

#[test]
fn a_network_whose_release_or_crosspond_answers_for_no_switch_is_offered_none() {
    for older in [release::PROGRAM, crosspond::PROGRAM] {
        let fake = Fake {
            without_switches: Some(older),
            ..Fake::default()
        };
        recommending(Some(RECOMMENDED), &fake, new()).unwrap();
        names_nobody_to_link_with(&fake);
    }
}

#[test]
fn a_pack_without_phone_notices_or_the_software_page_loses_what_is_said_of_it_alone() {
    let push = push_contract::PROGRAM;
    for missing in [push, UPDATES] {
        let fake = without(missing);
        recommending(Some(RECOMMENDED), &fake, new()).unwrap();
        let desk = &fake.chain.borrow().desk;
        let (_, list) = desk.page(SET_UP);
        assert_eq!(list.contains(PHONE), missing != push);
        let (_, receiving) = desk.page(RECEIVING);
        assert_eq!(receiving.contains("Software"), missing != UPDATES);
        let (_, providers) = desk.page("Setting up other AI providers");
        assert_eq!(providers.contains("Software"), missing != UPDATES);
        let asked = usize::from(missing != push);
        assert_eq!(desk.requests.len(), asked, "without {missing}");
    }
}

/// Without a coordinator an invite leads in on the founder's own Wi-Fi alone.
#[test]
fn how_teammates_connect_from_elsewhere_is_told_only_where_a_coordinator_leads_them_in() {
    for (coordinators, is_told) in [
        (vec![by_link::server(7, "relay.example:9100")], true),
        (Vec::new(), false),
    ] {
        let fake = Fake {
            coordinators,
            ..Fake::default()
        };
        run(&fake, new()).unwrap();
        let desk = &fake.chain.borrow().desk;
        let (_, text) = desk.page("Add people");
        assert_eq!(text.contains("**coordinator**"), is_told);
    }
}

/// The links that stand alone on a line, each shown as the thing it leads to.
fn alone(text: &str) -> Vec<&str> {
    let lines = text.lines();
    lines
        .filter_map(|line| line.strip_prefix('<')?.strip_suffix('>'))
        .collect()
}

#[test]
fn each_switch_is_the_link_by_which_its_own_program_knows_the_network_the_pack_recommends() {
    let fake = founded("en", Some(RECOMMENDED));
    let desk = &fake.chain.borrow().desk;
    let offered = Offered {
        network: RECOMMENDED.network,
        origin: RECOMMENDED.origin.to_owned(),
    };
    for (title, program, what) in [
        (RECEIVING, release::PROGRAM, release::FROM),
        (TALKING, crosspond::PROGRAM, CHANNEL),
        (TALKING, forge_sync::PROGRAM, forge_sync::CODE),
    ] {
        let (_, text) = desk.page(title);
        let mut switches = alone(text).into_iter();
        let switch = switches.find(|switch| switch.contains(program));
        let switch = switch.unwrap_or_else(|| panic!("{title} has the switch of {program}"));
        let link = ducklink::Link::parse(switch).unwrap();
        assert_eq!(link.chain.authority(), CHAIN);
        assert_eq!(
            (link.program.as_str(), link.tail[0].as_str()),
            (program, what)
        );
        let (path, rest) = link.tail[1..].split_at(3);
        assert_eq!(Offered::read(path), Some(offered.clone()));
        let of_code = program == forge_sync::PROGRAM;
        assert_eq!(
            rest.first().map(String::as_str),
            RECOMMENDED.code.filter(|_| of_code)
        );
        assert!(
            screens(text).is_empty(),
            "{title} presses nothing of its own"
        );
    }
}

/// The network whose code is to copy may let nobody, and a founding may go on that an earlier pack began.
#[test]
fn the_source_of_the_apps_is_told_of_only_where_it_can_be_copied_by_a_switch() {
    let told = |fake: &Fake, recommended: Recommended| {
        recommending(Some(recommended), fake, new()).unwrap();
        let desk = &fake.chain.borrow().desk;
        let (_, text) = desk.page(TALKING);
        let of_it = [forge_sync::PROGRAM, "harbor-programs", "apps are made"];
        let told = of_it.map(|words| text.contains(words));
        assert_eq!(alone(text).len(), 1 + usize::from(told[0]));
        told
    };
    assert_eq!(told(&Fake::default(), RECOMMENDED), [true; 3]);
    let with_none = Recommended {
        code: None,
        ..RECOMMENDED
    };
    assert_eq!(told(&Fake::default(), with_none), [false; 3]);
    assert_eq!(told(&without(forge_sync::PROGRAM), RECOMMENDED), [false; 3]);
    let older = Fake {
        without_switches: Some(forge_sync::PROGRAM),
        ..Fake::default()
    };
    assert_eq!(told(&older, RECOMMENDED), [false; 3]);
}

/// As json-render judges what these pages show by.
fn holds(condition: &Value, state: &Value) -> bool {
    if let Some(all) = condition.as_array().or(condition["$and"].as_array()) {
        return all.iter().all(|one| holds(one, state));
    }
    if let Some(any) = condition["$or"].as_array() {
        return any.iter().any(|one| holds(one, state));
    }
    let read = pointer::get(state, condition["$state"].as_str().unwrap());
    let read = read.unwrap_or(&Value::Null);
    let outcome = match (condition.get("eq"), condition.get("neq")) {
        (Some(same), _) => read == same,
        (None, Some(other)) => read != other,
        (None, None) => !matches!(read, Value::Null | Value::Bool(false)),
    };
    outcome != (condition["not"] == json!(true))
}

/// What the list says of phone notices as `state` has them, in no order.
fn said_of_phone_notices(desk: &Desk, state: &Value) -> Vec<String> {
    const ASKED: [&str; 5] = ["/waking", "/route", "/asked", "/tie", "/reaching"];
    let (_, text) = desk.page(SET_UP);
    let mut specs = screens(text).into_iter().map(|screen| spec(&screen));
    let asks = specs.find(|spec| ASKED.iter().all(|path| spec.queries.contains_key(*path)));
    let spec = asks.expect("a screen of the list asks how phone notices stand");
    let shown = spec.elements.values().filter(|element| {
        let stands = element.visible.as_ref().filter(|stands| {
            let stands = stands.to_string();
            ASKED.iter().any(|path| stands.contains(path))
        });
        (element.kind == "Text") & stands.is_some_and(|stands| holds(stands, state))
    });
    let mut said: Vec<String> = shown
        .map(|element| match &element.props["text"] {
            Value::String(words) => words.clone(),
            read => pointer::get(state, read["$state"].as_str().unwrap())
                .and_then(Value::as_str)
                .unwrap()
                .to_owned(),
        })
        .collect();
    said.sort();
    said
}

#[test]
fn the_list_says_how_phone_notices_stand_whatever_push_and_crosspond_answer() {
    let fake = founded("en", Some(RECOMMENDED));
    let desk = &fake.chain.borrow().desk;
    let harbor = abi::hex(&RECOMMENDED.network);
    let through = |network: &str| json!({ "waking": { "through": network }, "route": {} });
    let after_the_yes = |stands: Value| json!({ "asked": { "stands": stands } });
    let (open, failed) = (
        json!({ "open": "07" }),
        json!({ "why": "it does not answer" }),
    );
    let switched_off = json!({ "route": {}, "tie": open });
    let mut not_made = after_the_yes(json!("for_a_link"));
    not_made["reaching"] = failed;
    let about = "Your iPhone can alert you when someone mentions you, even when Ducktape is closed. Choose See the request, then Approve. You only need to do this once for all of pond. Notifications go through harbor, but they're encrypted so nobody there can read them.";
    let by_harbor = "Notifications reach your phone even when Ducktape is closed. They go through harbor, which can't read what they say.";
    let by_another = "Notifications reach your phone even when Ducktape is closed.";
    let while_open = "Notifications now reach your phone only while Ducktape is open.";
    let start_again = "To get them when it is closed too, open Phone notices in Software and press Choose where it runs. Then switch it on for the computer that ran it before.";
    let waits = "You approved this. Notifications start once pond and harbor are connected. You don't have to approve it again.";
    let no_link = "Your workspace could not connect to harbor, so no notifications come yet. To try again, turn on chat with harbor or its updates. The reason was:";
    let asked = "You approved this. Your workspace has asked harbor to pass your notifications on and is waiting for its answer. You don't have to approve it again.";
    let not_started = "Notifications for when Ducktape is closed could not be started. If you have your team of agents, tell chief in #founders what it says below.";
    let ended = json!({ "ended": { "why": "nobody passes them on" } });
    let cases: [(Value, &[&str]); 9] = [
        (json!({}), &[while_open, about]),
        (through(&harbor), &[by_harbor]),
        (through("06"), &[by_another]),
        (json!({ "route": {} }), &[while_open]),
        (switched_off, &[while_open, start_again]),
        (after_the_yes(json!("for_a_link")), &[waits]),
        (not_made, &[no_link, "it does not answer"]),
        (after_the_yes(json!({ "for_its_answer": {} })), &[asked]),
        (
            after_the_yes(ended),
            &[not_started, "nobody passes them on"],
        ),
    ];
    for (state, expected) in cases {
        assert_eq!(said_of_phone_notices(desk, &state), expected, "{state}");
    }
}

#[test]
fn the_list_ticks_the_shared_channel_exactly_when_its_switch_reads_on() {
    let fake = founded("en", Some(RECOMMENDED));
    let desk = &fake.chain.borrow().desk;
    let (_, list) = desk.page(SET_UP);
    let mut specs = screens(list).into_iter().map(|screen| spec(&screen));
    let spec = specs.find(|spec| spec.queries.contains_key("/channel"));
    let spec = spec.expect("a screen of the list asks how the channel stands");
    let question = spec.queries["/channel"].as_ref().unwrap();
    assert_eq!(question.program, crosspond::PROGRAM);
    let network = abi::hex(&RECOMMENDED.network);
    let asked = json!({ "role_from": { "network": network, "role": MESSAGES } });
    assert_eq!(question.query, asked);
    let (talking, _) = desk.page(TALKING);
    let tutorial = format!("duck://{CHAIN}/@{}/{talking}", pages::PROGRAM);
    let mut elements = spec.elements.values();
    assert!(elements.any(|element| element.props.get("href") == Some(&json!(tutorial))));
    for (open, decided) in [(None, false), (None, true), (Some(7), true)] {
        let role = RoleFrom { open, decided };
        let on = Stands::of(&role, (open.is_some(), None), None) == Stands::On;
        let state = json!({ "channel": { "open": open, "decided": decided } });
        let mut elements = spec.elements.values();
        let ticked = elements.any(|element| {
            let stands = element.visible.as_ref();
            let stands = stands.filter(|stands| stands.to_string().contains("/channel/"));
            (element.props.get("name") == Some(&json!("CircleCheck")))
                & stands.is_some_and(|stands| holds(stands, &state))
        });
        assert_eq!(ticked, on, "{state}");
    }
}

#[test]
fn a_founding_cut_anywhere_makes_nothing_twice() {
    let fake = founded("en", Some(RECOMMENDED));
    let whole = fake.chain.borrow().desk.clone();
    {
        let desk = &mut fake.chain.borrow_mut().desk;
        desk.pages.clear();
        desk.in_folders
            .retain(|(folder, _)| folder == ONBOARDING.folder);
        desk.folders.truncate(1);
        desk.top = vec![Child::Folder(1)];
    }
    fake.sent.borrow_mut().clear();
    recommending(Some(RECOMMENDED), &fake, resume(Action::Continue)).unwrap();
    assert!(ops(&fake, approvals::PROGRAM).is_empty());
    assert_eq!(fake.chain.borrow().desk.pages, whole.pages);
    assert_eq!(fake.chain.borrow().desk.top, whole.top);
    fake.sent.borrow_mut().clear();
    recommending(Some(RECOMMENDED), &fake, resume(Action::Continue)).unwrap();
    for program in [pages::PROGRAM, hierarchy::PROGRAM] {
        assert!(ops(&fake, program).is_empty(), "{program}");
    }
}

/// The pages name the team and its rooms in their sentences, since what stands round a name in Korean
/// depends on how it ends.
#[test]
fn the_words_name_the_team_and_the_rooms_as_they_are() {
    let mut names = super::super::team::names();
    names.sort_unstable();
    assert_eq!(names, ["chief", "reviewer", "tech"]);
    let rooms: Vec<&str> = starting_team::rooms().collect();
    assert_eq!(rooms, ["founders"]);
    assert_eq!(super::super::team::room(), "founders");
    let mut members = ONBOARDING.members.iter();
    let chief = members.find(|member| member.name == "chief").unwrap();
    assert_eq!(chief.listen, rooms);
}
