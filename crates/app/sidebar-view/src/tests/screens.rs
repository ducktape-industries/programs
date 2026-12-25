//! The phone's three places, a program's list, a line's sheet and apps being put on Desk for the design
//! canvas, on a network whose rooms, folders and programs read like a team's, and in a computer's column
//! Resources and Tidy's line.
use super::*;
use view::methods::{HostRoute, HostSession, Session, WatchSlotFolderListed, WatchSlotListed};
use view::testing::{Screen, export_screens};
use view::wire;

const APPS: [(&str, &str, &str, view::Tint); 12] = [
    (
        "activity",
        "Activity",
        "icons/activity.svg",
        view::Tint::Blue,
    ),
    (
        "approvals",
        "Approvals",
        "icons/shield-check.svg",
        view::Tint::Green,
    ),
    (
        "arcade",
        "Arcade",
        "icons/gamepad-2.svg",
        view::Tint::Violet,
    ),
    ("board", "Board", "icons/kanban.svg", view::Tint::Orange),
    (
        "chat",
        "Chat",
        "icons/messages-square.svg",
        view::Tint::Blue,
    ),
    ("compute", "Compute", "icons/cpu.svg", view::Tint::Lime),
    ("files", "Files", "icons/folder.svg", view::Tint::Amber),
    ("forge", "Forge", "icons/git-branch.svg", view::Tint::None),
    ("pages", "Pages", "icons/file-text.svg", view::Tint::Teal),
    ("sketch", "Sketch", "icons/pencil.svg", view::Tint::Pink),
    ("task", "Tasks", "icons/circle-check.svg", view::Tint::Green),
    ("wake", "Wake", "icons/bell.svg", view::Tint::Red),
];

fn answers_the_roster(cx: &TestAppContext) {
    cx.host().handle::<Asked<Programs>>(|query| {
        Ok(match query {
            programs::Query::Roster => programs::Reply::Roster {
                height: 10,
                programs: (APPS.iter().zip(1u8..))
                    .map(|((program, ..), code)| programs::Entry {
                        program: (*program).into(),
                        code: BlobId::Sha256([code; 32]),
                        params: Vec::new(),
                    })
                    .collect(),
                views: Vec::new(),
            },
            programs::Query::Renames(_) => programs::Reply::Renames(Vec::new()),
            programs::Query::Program(_) => programs::Reply::Program {
                height: 10,
                entry: None,
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host().handle::<BlobManifest>(|code| {
        let app = (APPS.iter().zip(1u8..))
            .find(|(_, at)| code == format!("sha256:{}", format!("{at:02x}").repeat(32)));
        Ok(app.map(|((_, _, icon, tint), _)| {
            let mut manifested = manifest_naming(icon);
            let manifest = (manifested.view.as_mut()).and_then(|view| view.manifest.as_mut());
            manifest.expect("a view's manifest").tint = *tint;
            manifested
        }))
    });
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
        tree.put(Parent::Folder(1), filed(&address, Parent::Folder(1)));
    }
    tree.put(Parent::Top, filed("chat/engineering", Parent::Top));
    tree.put(Parent::Top, filed("chat/QA", Parent::Top));
    shared(&cx, &tree);
    answers_the_roster(&cx);
    let _node = cx.host().stand::<Hierarchy>();
    let session = cx.host().stream::<HostSession>();
    let rail = cx.host().stream::<WatchSlotRail>();
    let listed = cx.host().stream::<WatchSlotListed>();
    let by_level = cx.host().stream::<WatchSlotFolderListed>();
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
            .map(|(program, label, ..)| SlotRow {
                program: (*program).into(),
                label: (*label).into(),
                badge: i64::from(matches!(*program, "chat" | "approvals")),
                ..SlotRow::default()
            })
            .collect(),
    });
    listed.send(chat_listed());
    by_level.send(chat_listed());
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
        long_press(&mut cx, &format!("row-{}", open_key(program, item)));
        cx.simulate_click("sidebar-menu/star");
        cx.run_until_parked();
    }
    cx
}

fn long_press(cx: &mut TestAppContext, key: &str) {
    let handler = (cx.interactivity(key).on_click).expect("a line takes a press");
    cx.tick(vec![wire::Event::Click {
        handler,
        event: wire::click::Click::Touch {
            position: Default::default(),
            tap_count: 1,
            long_press: true,
        },
    }]);
    cx.run_until_parked();
}

fn open(state: &str) -> TestAppContext {
    let mut cx = team();
    let place = match state {
        "sheet" => "workspace",
        "list" | "putting" | "apps" => "resources",
        place => place,
    };
    cx.host().stream::<HostRoute>().send(place.to_owned());
    cx.run_until_parked();
    if matches!(state, "putting" | "apps") {
        cx.simulate_click("apps-put");
        for app in ["app-task", "app-pages"] {
            cx.simulate_click(app);
        }
        cx.run_until_parked();
    }
    if state == "apps" {
        let desk = "desk".to_owned();
        cx.host().stream::<HostRoute>().send(desk);
        cx.run_until_parked();
    }
    if place == "workspace" {
        cx.simulate_click("folder-1");
        cx.run_until_parked();
    }
    if state == "list" {
        let levels = cx.host().stream::<view::methods::SlotFolderList>();
        cx.simulate_click("app-chat");
        levels.send(chat_rooms(&[
            "engineering",
            "QA",
            "design",
            "모바일",
            "사이드바",
        ]));
        cx.run_until_parked();
    }
    if state == "sheet" {
        long_press(&mut cx, "filed-chat/engineering");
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

const SCREENS: [Screen; 7] = [
    screen("desk"),
    screen("workspace"),
    screen("resources"),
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

fn column(_: &str) -> TestAppContext {
    let mut cx = open("apps");
    cx.simulate_touch(false);
    cx.simulate_resize(280., 684.);
    cx.run_until_parked();
    cx.simulate_click("mode-resources");
    cx.run_until_parked();
    cx
}

#[test]
fn export_the_columns_resources() {
    let resources = Screen {
        width: 280,
        touch: false,
        ..screen("column-resources")
    };
    export_screens(
        "SIDEBAR_COLUMN_SCREEN_EXPORT",
        "sidebar-column",
        &[resources],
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
