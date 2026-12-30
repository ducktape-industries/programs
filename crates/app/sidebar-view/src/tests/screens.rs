//! The phone's three places, Resources before anything was opened from it, with a group unfolded and
//! while an app is looked for, a program's list, a line's sheet and apps being put on Desk for the
//! design canvas, on a network whose rooms, folders and programs read like a team's, and in a
//! computer's column Resources and Tidy's line, and what waits on the reader in both.
use store::glance::{Glance, GlanceMark};

use super::glances::says;
use super::phone::hold;
use super::*;
use view::methods::{HostRoute, HostSession, Session};
use view::testing::{Screen, export_screens};

/// Each app: its program, its name, its icon and tint, and the group it is in, if any.
const APPS: [(&str, &str, &str, view::Tint, &str); 24] = [
    (
        "approvals",
        "Approvals",
        "icons/circle-check.svg",
        view::Tint::None,
        "",
    ),
    (
        "canvas",
        "Canvas",
        "icons/pen-tool.svg",
        view::Tint::None,
        "",
    ),
    (
        "chat",
        "Chat",
        "icons/messages-square.svg",
        view::Tint::Blue,
        "",
    ),
    ("files", "Files", "icons/folder.svg", view::Tint::Amber, ""),
    ("forge", "Forge", "icons/hammer.svg", view::Tint::Orange, ""),
    ("harness", "Agents", "icons/bot.svg", view::Tint::Violet, ""),
    ("now", "Now", "icons/activity.svg", view::Tint::Lime, ""),
    (
        "pages",
        "Pages",
        "icons/file-text.svg",
        view::Tint::Amber,
        "",
    ),
    (
        "quickchat",
        "Quickchat",
        "icons/message-circle.svg",
        view::Tint::None,
        "",
    ),
    ("secrets", "Secrets", "icons/lock.svg", view::Tint::None, ""),
    ("sketch", "Sketch", "icons/pencil.svg", view::Tint::None, ""),
    (
        "task",
        "Tasks",
        "icons/list-checks.svg",
        view::Tint::Green,
        "",
    ),
    (
        "updates",
        "Apps",
        "icons/package.svg",
        view::Tint::Green,
        "Monitor",
    ),
    (
        "compute",
        "Compute",
        "icons/cpu.svg",
        view::Tint::Green,
        "Monitor",
    ),
    (
        "crosspond",
        "Crosspond",
        "icons/arrow-right-left.svg",
        view::Tint::Teal,
        "Monitor",
    ),
    (
        "explorer",
        "Explorer",
        "icons/compass.svg",
        view::Tint::None,
        "Monitor",
    ),
    (
        "model",
        "Models",
        "icons/gauge.svg",
        view::Tint::None,
        "Monitor",
    ),
    (
        "nodes",
        "Nodes",
        "icons/server.svg",
        view::Tint::Blue,
        "Monitor",
    ),
    (
        "arcade",
        "Arcade",
        "icons/gamepad-2.svg",
        view::Tint::Pink,
        "More",
    ),
    (
        "huddle",
        "Huddle",
        "icons/video.svg",
        view::Tint::Red,
        "More",
    ),
    (
        "members",
        "Members",
        "icons/users.svg",
        view::Tint::Teal,
        "More",
    ),
    (
        "connect",
        "Outside agents",
        "icons/bot.svg",
        view::Tint::Teal,
        "More",
    ),
    (
        "arena",
        "Pulse Arena",
        "icons/crosshair.svg",
        view::Tint::Lime,
        "More",
    ),
    (
        "speech",
        "Speech",
        "icons/audio-lines.svg",
        view::Tint::Violet,
        "More",
    ),
];

const OPENED: [&str; 4] = ["app-task", "app-harness", "app-model", "app-files"];

fn said() -> Vec<(&'static str, Glance)> {
    let at_work: Vec<u64> = (1..=3).collect();
    vec![
        ("task", says("8 wait on you", GlanceMark::Due, &[])),
        ("harness", says("3 at work", GlanceMark::Works, &at_work)),
        ("model", says("1 account signed out", GlanceMark::Due, &[])),
    ]
}

fn knows_who_works(cx: &TestAppContext) {
    let people = ["tech", "reviewer", "grace"].into_iter().zip(1..);
    let people: Vec<identity_role::Known> = people
        .map(|(name, number)| {
            let profile = identity_role::Profile {
                number,
                name: name.into(),
                kind: identity_role::Kind::User,
            };
            profile.into()
        })
        .collect();
    cx.host()
        .handle::<Asked<identity_role::Contract>>(move |query| {
            let answer = identity_role::mock::found(&people, &query);
            Ok(answer.unwrap_or_else(|| panic!("unexpected query: {query:?}")))
        });
}

/// The apps' own programs, each by code of its own: Chat, which keeps a list, and those that say
/// something at a glance and keep none.
fn answers_the_roster(cx: &TestAppContext) -> Network {
    let running: Vec<programs_role::Entry> = (APPS.iter().zip(1u8..))
        .map(|((program, ..), code)| programs_role::Entry {
            program: (*program).into(),
            code: BlobId::Sha256([code; 32]),
            params: Vec::new(),
        })
        .collect();
    let codes = |runs_it: &dyn Fn(&str) -> bool| -> Vec<[u8; 32]> {
        let run = (APPS.iter().zip(1u8..)).filter(|((program, ..), _)| runs_it(program));
        run.map(|(_, code)| [code; 32]).collect()
    };
    let glances = |program: &str| said().iter().any(|(one, _)| *one == program);
    let network = Network::answering(cx, codes(&|program| program == "chat"), codes(&glances));
    network.glances(said());
    cx.host().handle::<Asked<Programs>>(move |query| {
        Ok(match query {
            programs_role::Query::Roster => programs_role::Reply::Roster {
                height: 10,
                programs: running.clone(),
                views: Vec::new(),
            },
            programs_role::Query::Renames(_) => programs_role::Reply::Renames(Vec::new()),
            programs_role::Query::Program(program) => programs_role::Reply::Program {
                height: 10,
                entry: running.iter().find(|one| one.program == program).cloned(),
            },
            programs_role::Query::Names { names, .. } => programs_role::mock::held(names, None),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host().handle::<BlobManifest>(|code| {
        let app = (APPS.iter().zip(1u8..))
            .find(|(_, at)| code == format!("sha256:{}", format!("{at:02x}").repeat(32)));
        Ok(app.map(|((_, _, icon, tint, _), _)| {
            let mut manifested = manifest_naming(icon);
            let manifest = (manifested.view.as_mut()).and_then(|view| view.manifest.as_mut());
            manifest.expect("a view's manifest").tint = *tint;
            manifested
        }))
    });
    network
}

fn team() -> TestAppContext {
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    for (id, name) in [
        (1, "앱"),
        (2, "네트워크"),
        (3, "에이전트"),
        (4, "디자인"),
        (5, "리포트"),
    ] {
        tree.put(Parent::Top, folder(id, name));
    }
    for room in ["모바일", "사이드바"] {
        let address = crate::workspace::address("chat", room).expect("a room's address");
        tree.put(Parent::Folder(1), filed(&address));
    }
    tree.put(Parent::Top, filed("chat/engineering"));
    tree.put(Parent::Top, filed("chat/QA"));
    shared(&cx, &tree);
    let network = answers_the_roster(&cx);
    let listed = ["engineering", "QA", "design", "모바일", "사이드바"];
    network.lists("chat", rooms(&listed));
    knows_who_works(&cx);
    let _node = cx.host().stand::<Hierarchy>();
    let session = cx.host().stream::<HostSession>();
    let rail = cx.host().stream::<WatchSlotRail>();
    let heard = cx.host().stream::<view::methods::WatchSlotUnread>();
    let openings = openings(&cx);
    cx.open::<Sidebar>();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 684.);
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    rail.send(SlotRail {
        rows: (APPS.iter())
            .map(|(program, label, _, _, group)| SlotRow {
                program: (*program).into(),
                label: (*label).into(),
                group: (!group.is_empty()).then(|| (*group).into()),
                badge: i64::from(matches!(*program, "chat" | "approvals")),
                ..SlotRow::default()
            })
            .collect(),
    });
    for (program, item, title) in [
        ("chat", "QA", "#QA"),
        ("chat", "engineering", "#engineering"),
        ("pages", "1", "폰의 첫 화면"),
        ("task", "1595", "폰 첫 화면을 사이드바로"),
        ("forge", "programs", "programs"),
        ("sketch", "9", "독 배치"),
        ("pages", "2", "12월 네트워크 비용"),
        ("chat", "design", "#design"),
    ] {
        openings.send(opened(0, program, item, title));
    }
    heard.send(unread(&[("chat", "QA", 4), ("task", "1595", 5)]));
    cx.run_until_parked();
    for (program, item) in [("chat", "QA"), ("pages", "1")] {
        hold(&mut cx, &format!("row-{}", open_key(program, item)));
        cx.simulate_click("sidebar-menu/star");
        cx.run_until_parked();
    }
    cx
}

fn open(state: &str) -> TestAppContext {
    let mut cx = team();
    let place = match state {
        "sheet" => "workspace",
        "first" | "unfolded" | "finding" | "list" | "putting" | "apps" => "resources",
        place => place,
    };
    cx.host().stream::<HostRoute>().send(place.to_owned());
    cx.run_until_parked();
    if matches!(state, "resources" | "unfolded" | "putting" | "apps") {
        for app in std::iter::once("shelf-Monitor").chain(OPENED) {
            cx.simulate_click(app);
            cx.run_until_parked();
        }
        if state != "unfolded" {
            cx.simulate_click("shelf-Monitor");
        }
    }
    if matches!(state, "putting" | "apps") {
        for app in std::iter::once("apps-put").chain(OPENED) {
            cx.simulate_click(app);
        }
    }
    if state == "finding" {
        cx.simulate_click("sidebar-find");
        cx.simulate_input("sidebar-find-text", "co");
    }
    cx.run_until_parked();
    if state == "apps" {
        let desk = "desk".to_owned();
        cx.host().stream::<HostRoute>().send(desk);
        cx.run_until_parked();
    }
    if state == "list" {
        cx.simulate_click("app-chat");
        cx.run_until_parked();
    }
    if state == "sheet" {
        hold(&mut cx, "filed-chat/engineering");
    }
    cx
}

const fn screen(name: &'static str) -> Screen {
    Screen {
        name,
        state: name,
        width: 390,
        height: 684,
        touch: true,
    }
}

const SCREENS: [Screen; 10] = [
    screen("desk"),
    screen("workspace"),
    screen("resources"),
    screen("first"),
    screen("unfolded"),
    screen("finding"),
    screen("list"),
    screen("sheet"),
    screen("putting"),
    screen("apps"),
];

#[test]
fn export_the_phones_places() {
    export_screens(
        "SIDEBAR_SCREEN_EXPORT",
        "sidebar-phone",
        &SCREENS,
        open,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}

fn column(state: &str) -> TestAppContext {
    let mut cx = open("apps");
    cx.simulate_touch(false);
    cx.simulate_resize(280., 684.);
    cx.run_until_parked();
    let pressed = match state {
        "column-putting" => Some("apps-put"),
        "column-unfolded" => Some("shelf-Monitor"),
        _ => None,
    };
    for key in std::iter::once("mode-resources").chain(pressed) {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    cx
}

const fn beside_the_panes(name: &'static str, width: u32) -> Screen {
    Screen {
        width,
        height: 900,
        touch: false,
        ..screen(name)
    }
}

const COLUMNS: [Screen; 4] = [
    beside_the_panes("column-resources", 300),
    beside_the_panes("column-narrow", 220),
    beside_the_panes("column-putting", 300),
    beside_the_panes("column-unfolded", 300),
];

#[test]
fn export_the_columns_resources() {
    export_screens(
        "SIDEBAR_COLUMN_SCREEN_EXPORT",
        "sidebar-column",
        &COLUMNS,
        column,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}

const fn told(name: &'static str, state: &'static str, width: u32, touch: bool) -> Screen {
    Screen {
        name,
        state,
        width,
        height: 480,
        touch,
    }
}

const TIDIED: [Screen; 6] = [
    told("phone", "phone", 390, true),
    told("phone-narrow", "phone", 320, true),
    told("phone-undo", "phone-undo", 390, true),
    told("column", "column", 280, false),
    told("column-narrow", "column", 220, false),
    told("column-undo", "column-undo", 280, false),
];

#[test]
fn export_tidys_line() {
    export_screens(
        "SIDEBAR_TIDY_SCREEN_EXPORT",
        "sidebar-tidy",
        &TIDIED,
        tidy_line::drawn,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}

const fn over_desk(name: &'static str, state: &'static str, width: u32, touch: bool) -> Screen {
    Screen {
        height: 844,
        ..told(name, state, width, touch)
    }
}

const WAITING: [Screen; 9] = [
    over_desk("phone", "phone", 390, true),
    over_desk("phone-narrow", "phone", 320, true),
    over_desk("phone-folded", "phone-folded", 390, true),
    over_desk("phone-opened", "phone-opened", 390, true),
    over_desk("column", "column", 300, false),
    over_desk("column-narrow", "column", 220, false),
    over_desk("column-folded", "column-folded", 300, false),
    over_desk("column-opened", "column-opened", 300, false),
    over_desk("column-answered", "column-answered", 300, false),
];

#[test]
fn export_what_waits() {
    export_screens(
        "SIDEBAR_WAITS_SCREEN_EXPORT",
        "sidebar-waits",
        &WAITING,
        waits::drawn,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}
