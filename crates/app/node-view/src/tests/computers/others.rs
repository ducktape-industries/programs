//! Every computer of the network, whoever it belongs to: each once in the list with whose it is, what one
//! runs, and the link that opens it by any of its keys.
use view::testing::{Screen, export_screens};

use super::*;

const ANNEX: [u8; 32] = [0x33; 32];
const STRAY: [u8; 32] = [0x55; 32];
const HALL: [u8; 32] = [0x66; 32];
const KEEPER: u64 = 3;

fn others_row(key: &[u8]) -> String {
    format!("nodes-other-{}", abi::hex(key))
}

fn owned_by(key: [u8; 32], owner: Option<u64>) -> Machine {
    Machine {
        key: key.to_vec(),
        owner,
        asks: None,
        says_name: None,
        may: Vec::new(),
        ..shed()
    }
}

fn agents() -> Vec<identity_role::Profile> {
    vec![
        agent(20, "scout", READER, true),
        agent(KEEPER, "keeper", 7, true),
    ]
}

fn a_network() -> (TestAppContext, Shared) {
    let mine = Machine {
        node: Some(THIS.to_vec()),
        most: Some(limits::MOST),
        ..shed()
    };
    let mut lent = owned_by(ANNEX, Some(30));
    lent.lets(SHELL);
    lent.slots = vec![
        slot(5, SHELL, Some(vec![20])),
        sent_its_work(slot(6, LETTERS, None)),
        slot(7, SILENT, Some(vec![30])),
    ];
    lent.fails = Some("its code is newer than the computer.".into());
    let seated = Machine {
        node: Some(OTHER.to_vec()),
        slots: vec![sent_its_work(slot(8, LETTERS, None))],
        ..owned_by(HALL, Some(30))
    };
    let owns_itself = owned_by(STUDIO, Some(41));
    let machines = vec![mine, lent, seated, owns_itself, owned_by(STRAY, None)];
    opens_with(agents(), &THIS, machines)
}

fn opens_by_link(cx: &mut TestAppContext, key: &[u8]) {
    let routes = cx.host().stream::<HostRoute>();
    routes.send(format!("node/{}", abi::hex(key)));
    cx.run_until_parked();
}

#[test]
fn every_computer_is_listed_once_with_whose_it_is() {
    let (cx, _) = a_network();
    let shown = cx.texts();
    let own = texts_of(&cx, &row(SHED));
    let seat = "Validator · In sync".to_owned();
    assert!(own.contains(&seat), "the reader's own says it: {own:?}");
    assert_eq!(texts_of(&cx, "nodes-validators"), ["Other validators", "1"]);
    assert!(cx.find("nodes-row-0").is_none(), "{shown:?}");
    let hall = texts_of(&cx, "nodes-row-1");
    assert!(hall.contains(&"operated by guest".to_owned()), "{hall:?}");
    assert_eq!(texts_of(&cx, "nodes-others"), ["Other computers", "3"]);
    assert!(cx.find(&others_row(&HALL)).is_none(), "{shown:?}");
    assert!(cx.find(&others_row(&SHED)).is_none(), "{shown:?}");
    assert_eq!(
        texts_of(&cx, &others_row(&ANNEX)),
        ["33333333…3333", "operated by guest"]
    );
    assert_eq!(
        texts_of(&cx, &others_row(&STUDIO)),
        ["studio", "operated by keeper · Key 7b7b7b7b…7b7b"],
        "a computer's own account is not whose it is"
    );
    assert_eq!(
        texts_of(&cx, &others_row(&STRAY)),
        ["55555555…5555", "nobody's yet"]
    );
}

#[test]
fn a_computer_with_two_keys_that_seats_none_is_listed_once() {
    let beside = |key, other: [u8; 32]| Machine {
        node: Some(other.to_vec()),
        ..owned_by(key, Some(30))
    };
    let machines = vec![beside(HALL, ANNEX), beside(ANNEX, HALL)];
    let (mut cx, _) = opens_with(agents(), &THIS, machines);
    assert_eq!(texts_of(&cx, "nodes-others"), ["Other computers", "1"]);
    assert!(cx.find(&others_row(&ANNEX)).is_some());
    opens_by_link(&mut cx, &HALL);
    assert!(cx.find("nodes-other-title").is_some(), "{:?}", cx.texts());
    let listed = cx.interactivity(&others_row(&ANNEX)).aria.toggled;
    assert_eq!(listed, Some(view::Toggled::True), "by its other key too");
}

#[test]
fn what_somebody_elses_computer_runs_is_read_and_not_changed() {
    let (mut cx, _) = a_network();
    click(&mut cx, &others_row(&ANNEX));
    let app = |program: &str| format!("nodes-app-{program}");
    let fails = "It is on, but does not run: its code is newer than the computer.";
    assert_eq!(
        texts_of(&cx, &app(SHELL)),
        ["Commands", "Agents run commands on it.", "For scout", fails]
    );
    let letters = texts_of(&cx, &app(LETTERS));
    assert!(letters.contains(&"For everyone in Workshop".to_owned()));
    let silent = texts_of(&cx, &app(SILENT));
    assert_eq!(silent, [SILENT, fails], "older code says nothing of itself");
    for id in ["nodes-may-0", "nodes-everyone", "nodes-computer-remove"] {
        assert!(cx.find(id).is_none(), "{id}: {:?}", cx.texts());
    }
    click(&mut cx, &app(LETTERS));
    let software = "duck://workshop-0a1b2c3d/@example/software/example/letters";
    assert_eq!(cx.host().visited(LinkPlace::Here), [software]);
    click(&mut cx, &others_row(&STRAY));
    let nothing = say!(it_runs_nothing_for_network);
    assert!(cx.has_text(nothing), "{:?}", cx.texts());
    assert!(sent(&cx).is_empty());
}

#[test]
fn a_program_only_the_computer_itself_may_call_is_for_the_network() {
    let whom = |holds_its_key: identity_role::Profile, callers| {
        let mut machine = owned_by(STUDIO, Some(41));
        machine.lets(SHELL);
        machine.slots = vec![slot(5, SHELL, Some(callers))];
        let accounts = agents().into_iter().chain([holds_its_key]).collect();
        let (mut cx, _) = opens_with(accounts, &THIS, vec![machine]);
        click(&mut cx, &others_row(&STUDIO));
        texts_of(&cx, &format!("nodes-app-{SHELL}")).pop().unwrap()
    };
    let studio = || agent(41, "studio", KEEPER, false);
    assert_eq!(whom(studio(), vec![41]), "For the network itself");
    assert_eq!(whom(studio(), vec![41, 20]), "For scout");
    let nadia = identity_role::Profile {
        kind: identity_role::Kind::User,
        ..agent(41, "Nadia", KEEPER, false)
    };
    assert_eq!(whom(nadia, vec![41]), "For its owner");
    let writer = agent(41, "writer", KEEPER, true);
    assert_eq!(whom(writer, vec![41, 20]), "For its owner and scout");
}

#[test]
fn a_program_runs_without_the_part_its_computer_cannot_do() {
    let lacking = |lacks_a_part| {
        let mut machine = owned_by(ANNEX, Some(30));
        machine.lets(SHELL);
        machine.lacks = vec![(Capability::Shell, "its kernel confines nothing.".into())];
        machine.lacks_a_part = lacks_a_part;
        machine.slots = vec![slot(5, SHELL, Some(vec![20]))];
        let (mut cx, _) = opens_with(agents(), &THIS, vec![machine]);
        click(&mut cx, &others_row(&ANNEX));
        texts_of(&cx, &format!("nodes-app-{SHELL}"))
    };
    let words = ["Commands", "Agents run commands on it.", "For scout"];
    let fails = "It is on, but does not run: its kernel confines nothing.";
    assert_eq!(lacking(true), words);
    assert_eq!(lacking(false), [&words[..], &[fails]].concat());
}

#[test]
fn whoever_its_owner_let_in_is_named_and_an_open_computer_answers_everyone() {
    let whom = |is_open| {
        let mut lent = owned_by(ANNEX, Some(30));
        lent.lets(SHELL);
        lent.is_open = is_open;
        lent.slots = vec![slot(5, SHELL, Some(vec![30, 20, KEEPER]))];
        let (mut cx, _) = opens_with(agents(), &THIS, vec![lent]);
        click(&mut cx, &others_row(&ANNEX));
        texts_of(&cx, &format!("nodes-app-{SHELL}")).pop().unwrap()
    };
    assert_eq!(whom(false), "For its owner, scout and keeper");
    assert_eq!(whom(true), "For everyone in Workshop");
}

#[test]
fn a_link_opens_what_a_press_on_the_row_does_by_any_of_its_keys() {
    let opens = |key: &[u8]| {
        let (mut cx, _) = a_network();
        opens_by_link(&mut cx, key);
        cx
    };
    for key in [&SHED[..], &THIS] {
        let cx = opens(key);
        assert!(cx.find("nodes-computer-remove").is_some(), "{key:?}");
        assert!(cx.find("nodes-runs").is_none(), "its switches say it");
    }
    for key in [&HALL[..], &OTHER] {
        let cx = opens(key);
        assert!(cx.find("nodes-peer").is_some(), "{key:?}");
        let letters = texts_of(&cx, &format!("nodes-app-{LETTERS}"));
        let barred = "It is on, but does not run: its owner has not allowed all it needs.";
        assert_eq!(letters.last().map(String::as_str), Some(barred));
    }
    let cx = opens(&ANNEX);
    assert_eq!(texts_of(&cx, "nodes-other-title"), ["33333333…3333"]);
    assert!(cx.find("nodes-runs").is_some());
}

#[test]
fn a_computer_that_leaves_while_its_page_is_open_says_so() {
    let (mut cx, world) = a_network();
    let halo = cx.host().stand::<Halo>();
    opens_by_link(&mut cx, &ANNEX);
    world.borrow_mut().machines.retain(|one| one.key != ANNEX);
    halo.moved();
    cx.run_until_parked();
    assert!(cx.find("nodes-gone").is_some(), "{:?}", cx.texts());
    assert!(cx.find(&others_row(&ANNEX)).is_none());
}

#[test]
fn a_long_list_is_read_a_page_at_a_time_and_counted_once_it_is_whole() {
    let machine = |at: u8| owned_by([at; 32], Some(30));
    let machines = (1..=35).map(machine).collect();
    let (mut cx, _) = opens_with(agents(), &THIS, machines);
    let listed = |cx: &TestAppContext| {
        let is_listed = |at: &u8| cx.find(&others_row(&[*at; 32])).is_some();
        (1..=35).filter(is_listed).count()
    };
    assert_eq!(listed(&cx), 30);
    assert_eq!(texts_of(&cx, "nodes-others"), ["Other computers"]);
    click(&mut cx, "nodes-others-more");
    assert_eq!(listed(&cx), 35);
    assert_eq!(texts_of(&cx, "nodes-others"), ["Other computers", "35"]);
    assert!(cx.find("nodes-others-more").is_none());
}

#[test]
fn what_the_node_on_the_readers_computer_keeps_opens_from_its_page_and_leads_back() {
    let (mut cx, _) = a_network();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-computer-node");
    assert!(cx.find("nodes-this").is_some(), "{:?}", cx.texts());
    assert_eq!(cx.interactivity("nodes-picked").page, Some(2));
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("nodes-computer-remove").is_some());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("nodes-page").is_some(), "{:?}", cx.texts());
}

fn open(state: &str) -> TestAppContext {
    let (mut cx, _) = a_network();
    if state.starts_with("phone") {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
    }
    match state {
        "phone-list" => (),
        "own" | "phone-own" => click(&mut cx, &row(SHED)),
        "limits" | "phone-limits" => {
            click(&mut cx, &row(SHED));
            limits::sets_one(&mut cx);
        }
        "limited" => {
            click(&mut cx, &row(SHED));
            limits::sets_one(&mut cx);
            click(&mut cx, "nodes-limits-save");
        }
        "seated" => click(&mut cx, "nodes-row-1"),
        "another" | "phone-another" => click(&mut cx, &others_row(&ANNEX)),
        "phone-gone" => opens_by_link(&mut cx, &[0x99; 32]),
        other => panic!("no screen {other}"),
    }
    cx
}

const fn screen(name: &'static str, state: &'static str, height: u32, touch: bool) -> Screen {
    let width = if touch { 390 } else { 1280 };
    Screen {
        name,
        state,
        width,
        height,
        touch,
    }
}

const SCREENS: [Screen; 10] = [
    screen("desktop-own", "own", 1100, false),
    screen("desktop-limits", "limits", 900, false),
    screen("desktop-limited", "limited", 1100, false),
    screen("desktop-seated", "seated", 900, false),
    screen("desktop-another", "another", 900, false),
    screen("phone-list", "phone-list", 1100, true),
    screen("phone-own", "phone-own", 1200, true),
    screen("phone-limits", "phone-limits", 900, true),
    screen("phone-another", "phone-another", 844, true),
    screen("phone-gone", "phone-gone", 844, true),
];

#[test]
fn export_the_screens_of_computers() {
    export_screens(
        "COMPUTER_SCREEN_EXPORT",
        "computer-screens",
        &SCREENS,
        open,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}
