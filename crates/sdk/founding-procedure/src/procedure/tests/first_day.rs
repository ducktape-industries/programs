//! What a new network opens with, read off a desk that keeps what the founding made: each page, each
//! place in the Workspace, both tasks and each request, and each screen held to the program it asks.

use std::collections::BTreeSet;

use abi::open::Open;
use approvals_contract as approvals;
use crosspond_contract::offered::{CHANNEL, Offered};
use hierarchy_contract::{self as hierarchy, Child, Parent, Placed, Spot};
use json_render_spec::{Spec, check, misfit, pointer, read_whole};
use pages_contract as pages;
use serde_json::{Value, json};
use starting_team::ONBOARDING;
use store::things::{LinkThings, Thing};
use store::{PageResponse, PageRows};
use task_contract as task;

use super::super::first_day::UPDATES;
use super::*;

pub(super) const HOME: [u8; 32] = [6; 32];
const CHAIN: &str = "pond-06060606";

const RECEIVING: &str = "Receiving automatic updates";
const CONNECTING: &str = "Connecting to other workspaces";
const PHONE: &str = "Get notifications on your phone";

#[derive(Clone, Default)]
pub(super) struct Desk {
    pages: Vec<(u64, String, String)>,
    /// Each folder by its place here, with what it is for.
    folders: Vec<(String, String)>,
    /// What stands at the top and under each entry, in order.
    top: Vec<Child>,
    under: Vec<(String, String)>,
    in_folders: Vec<(String, String)>,
    tasks: Vec<task::TaskRow>,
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

    fn has(&self, title: &str) -> bool {
        self.pages.iter().any(|(_, titled, _)| titled == title)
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
            task::PROGRAM => {
                let task::Query::NewestInStatus {
                    status: task::Status::Todo,
                    ..
                } = decoded(query)
                else {
                    panic!("the founding looks for tasks nobody has started");
                };
                abi::encode(&task::Reply::Tasks(whole(self.tasks.clone())))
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
            task::PROGRAM => {
                let task::Op::Open {
                    title,
                    owner: None,
                    requester: None,
                    now,
                    links,
                    ..
                } = decoded(op)
                else {
                    panic!("a task to try is nobody's until somebody takes it");
                };
                assert!(links.is_empty());
                let id = 1 + self.tasks.len() as u32;
                let stamp = task::Stamp {
                    by: FOUNDER_ACCOUNT,
                    height: 1,
                    time: 0,
                };
                self.tasks.insert(
                    0,
                    task::TaskRow {
                        id,
                        title,
                        status: task::Status::Todo,
                        owner: None,
                        requester: None,
                        now,
                        created: stamp,
                        updated: stamp,
                        finished: None,
                        steps: 1,
                    },
                );
                abi::encode(&id)
            }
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
                        (Parent::Entry(above), Spot::Last) => {
                            self.under.push((above, filing.address));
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
        let (_, list) = desk.page("Set up pond");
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
    let (tasks, _) = desk.page("Try two tasks");
    let tasks = format!("@{}/{tasks}", pages::PROGRAM);
    let under: Vec<_> = (1..=2)
        .map(|n| (tasks.clone(), format!("@{}/{n}", task::PROGRAM)))
        .collect();
    assert_eq!(desk.under, under);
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
    let (_, page) = desk.page(PHONE);
    for request in &desk.requests {
        let link = format!("duck://{CHAIN}/@{}/{}", approvals::PROGRAM, request.n);
        assert!(page.contains(&link), "{link}");
    }
    assert_eq!(desk.requests.len(), 1);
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
    let (_, list) = desk.page("Set up pond");
    assert_eq!(
        screens(list).len(),
        2,
        "the list and the way to put it away"
    );
    assert!(!list.contains("##") & !list.contains("crosspond"));
    for title in [RECEIVING, CONNECTING] {
        let (_, text) = desk.page(title);
        let pressed = screens(text).len() + alone(text).len();
        assert_eq!(pressed, 0, "{title} has nothing to press");
    }
    assert!(!desk.has(PHONE));
    assert!(desk.requests.is_empty());
}

#[test]
fn where_nobody_is_recommended_the_pages_explain_and_press_nothing() {
    names_nobody_to_link_with(&founded("en", None));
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
        assert_eq!(desk.has(PHONE), missing != push);
        for title in ["Set up pond", CONNECTING] {
            let (_, text) = desk.page(title);
            assert_eq!(text.contains(PHONE), missing != push, "{title}");
        }
        let (_, receiving) = desk.page(RECEIVING);
        assert_eq!(receiving.contains("Software"), missing != UPDATES);
        let asked = usize::from(missing != push);
        assert_eq!(desk.requests.len(), asked, "without {missing}");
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
        (CONNECTING, crosspond::PROGRAM, CHANNEL),
    ] {
        let (_, text) = desk.page(title);
        let [switch] = alone(text)[..] else {
            panic!("{title} has one switch");
        };
        let link = ducklink::Link::parse(switch).unwrap();
        assert_eq!(link.chain.authority(), CHAIN);
        assert_eq!(
            (link.program.as_str(), link.tail[0].as_str()),
            (program, what)
        );
        assert_eq!(Offered::read(&link.tail[1..]), Some(offered.clone()));
        assert!(
            screens(text).is_empty(),
            "{title} presses nothing of its own"
        );
    }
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

/// What a page's screen that asks `path` says of `state`, in no order.
fn said(desk: &Desk, title: &str, path: &str, state: &Value) -> Vec<String> {
    let (_, text) = desk.page(title);
    let mut specs = screens(text).into_iter().map(|screen| spec(&screen));
    let asks = specs.find(|spec| spec.queries.keys().any(|it| it == path));
    let spec = asks.unwrap_or_else(|| panic!("no screen of {title} asks {path}"));
    let shown = spec.elements.values().filter(|element| {
        let stands = element.visible.as_ref();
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
fn the_page_about_phones_says_how_notices_stand_whatever_push_and_crosspond_answer() {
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
        (json!({}), &[while_open]),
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
        assert_eq!(said(desk, PHONE, "/waking", &state), expected, "{state}");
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
        desk.under.clear();
        desk.top = vec![Child::Folder(1)];
    }
    fake.sent.borrow_mut().clear();
    recommending(Some(RECOMMENDED), &fake, resume(Action::Continue)).unwrap();
    assert!(ops(&fake, task::PROGRAM).is_empty());
    assert!(ops(&fake, approvals::PROGRAM).is_empty());
    assert_eq!(fake.chain.borrow().desk.pages, whole.pages);
    assert_eq!(fake.chain.borrow().desk.top, whole.top);
    fake.sent.borrow_mut().clear();
    recommending(Some(RECOMMENDED), &fake, resume(Action::Continue)).unwrap();
    for program in [pages::PROGRAM, hierarchy::PROGRAM, task::PROGRAM] {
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
