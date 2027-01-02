//! An empty tab: what it offers before anything is typed, what it finds, which keys walk it, and what
//! it leaves to the sidebar, which alone writes down what was in front.
use store::found::FoundBy;
use view::methods::{
    ChainHeads, Creatable, Creatables, Head, HostRoute, HostSession, LinkPlace, NamedQuery,
    Session, WatchSlotCreatables, WatchSlotWindows,
};
use view::testing::{Screen, StreamSender, export_screens};
use view::wire;

use super::finding::{Held, answers, found, link, network_finds};
use super::network::rooms;
use super::screens::{answers_the_roster, every_app, knows_who_works};
use super::*;
use crate::lately::Lately;
use crate::shape::LATELY;

const FIELD: &str = "new-tab-field";
const ALL_APPS: &str = "new-tab-all-apps";
const MINUTE: u64 = 60_000;
const NOW: u64 = 30 * 24 * 60 * MINUTE;

/// What was in front before, the last first: its program, item and title, and how many minutes ago it
/// was left.
type WasOpen = (&'static str, &'static str, &'static str, u64);

const FEW: [WasOpen; 4] = [
    ("chat", "design", "#design", 2),
    ("pages", "2", "12월 네트워크 비용", 14),
    ("task", "1595", "폰 첫 화면을 사이드바로", 60),
    ("forge", "programs", "programs", 180),
];

const MANY: [WasOpen; 11] = [
    ("sketch", "9", "독 배치", 240),
    ("chat", "QA", "#QA", 300),
    ("pages", "7", "빈 탭에서 바로 시작하기", 420),
    ("files", "shared/design/empty-tab/plan.md", "plan.md", 600),
    ("task", "3598", "A new tab shows what you last opened", 1440),
    ("chat", "engineering", "#engineering", 1500),
    ("canvas", "sidebar", "sidebar.grida", 2880),
    (
        "pages",
        "11",
        "What the next builder has to know before the sidebar moves to its own window",
        4320,
    ),
    ("forge", "app", "app", 5760),
    ("chat", "design-reviews", "#design-reviews", 7200),
    ("harness", "tech", "tech", 8640),
];

fn left(opened: &[WasOpen]) -> Lately {
    let mut lately = Lately::default();
    for (program, item, title, minutes) in opened.iter().rev() {
        let pane = SlotPane {
            program: (*program).into(),
            item: (*item).into(),
            title: (*title).into(),
        };
        lately.leave(pane, NOW - minutes * MINUTE);
    }
    lately
}

struct Tab {
    cx: TestAppContext,
    windows: StreamSender<WatchSlotWindows>,
}

impl Tab {
    /// An empty tab where `opened` was in front before and `panes` stand in the window it is in.
    fn on(opened: &[WasOpen], panes: &[(u32, &str, &str)]) -> Tab {
        Tab::after(None, opened, panes)
    }

    /// As [`Tab::on`], where one that was closed left its `state` to the next pane opened on the page.
    fn after(state: Option<&[u8]>, opened: &[WasOpen], panes: &[(u32, &str, &str)]) -> Tab {
        let cx = TestAppContext::new();
        shared(&cx, &Rc::new(Tree::default()));
        let network = answers_the_roster(&cx);
        network.lists("chat", rooms(&["QA", "design", "engineering"]));
        Tab::begun(cx, state, opened, panes)
    }

    /// An empty tab of a network whose programs find what each of them holds.
    fn finding(held: Held, opened: &[WasOpen]) -> Tab {
        let cx = TestAppContext::new();
        shared(&cx, &Rc::new(Tree::default()));
        network_finds(&cx.host(), held);
        Tab::begun(cx, None, opened, &[])
    }

    fn begun(
        mut cx: TestAppContext,
        state: Option<&[u8]>,
        opened: &[WasOpen],
        panes: &[(u32, &str, &str)],
    ) -> Tab {
        knows_who_works(&cx);
        cx.host().keep(LATELY, &left(opened));
        let session = cx.host().stream::<HostSession>();
        let windows = cx.host().stream::<WatchSlotWindows>();
        let route = cx.host().stream::<HostRoute>();
        route.hold(crate::new_tab::ROUTE.to_owned());
        match state {
            Some(state) => cx
                .restore::<Sidebar>(state)
                .expect("it takes what was left"),
            None => cx.open::<Sidebar>(),
        };
        cx.simulate_resize(845., 900.);
        session.send(Session {
            chain_id: "testnet#0a1b2c3d".into(),
            account: Some(READER),
            connected: true,
            ..Session::default()
        });
        windows.send(in_a_tab(panes));
        cx.host().stream::<WatchSlotRail>().send(every_app());
        let made = [("chat", "Chat"), ("pages", "Page"), ("task", "Task")];
        let made = made.map(|(program, label)| Creatable {
            program: program.into(),
            label: label.into(),
            said: None,
        });
        let made = Creatables { rows: made.into() };
        cx.host().stream::<WatchSlotCreatables>().send(made);
        cx.run_until_parked();
        cx.host().stream::<ChainHeads>().send(Head {
            time: NOW,
            ..Head::default()
        });
        cx.run_until_parked();
        // the app sends a pane somewhere once
        route.unhold();
        Tab { cx, windows }
    }

    fn types(&mut self, text: &str) {
        self.cx.simulate_input(FIELD, text);
        self.cx.run_until_parked();
    }

    fn presses(&mut self, keys: &[&str]) {
        for key in keys {
            self.cx.simulate_field_key(FIELD, key);
            self.cx.run_until_parked();
        }
    }

    /// The choice that Enter opens, by its id.
    fn picked(&self) -> String {
        fn of(node: &wire::Node) -> Option<String> {
            let is_picked =
                (node.interactivity()).is_some_and(|its| its.aria.selected == Some(true));
            match is_picked {
                true => node.key().map(str::to_owned),
                false => node.children().iter().find_map(of),
            }
        }
        of(self.cx.root()).expect("a choice is picked")
    }

    fn takes_down_the_button_on(&mut self, id: &str) {
        self.cx
            .simulate_mouse_down(id, press(view::Point::default()));
        self.cx.run_until_parked();
        let has_the_keys = self.cx.focused().and_then(wire::Node::key);
        assert_eq!(has_the_keys, Some(FIELD), "after a press on {id}");
    }

    fn has(&self, id: &str) -> bool {
        self.cx.find(id).is_some()
    }

    fn opened(&self) -> Vec<String> {
        self.cx.host().visited(LinkPlace::Here)
    }
}

/// An empty tab is a pane of its own to the slot, and the front of its window is none of its panes.
fn in_a_tab(panes: &[(u32, &str, &str)]) -> SlotWindows {
    let mut told = windows(0, 1, panes);
    for window in &mut told.windows {
        window.front_pane = window.panes.len() as u32;
    }
    told
}

#[test]
fn an_empty_tab_offers_what_was_left_last_and_the_apps_and_writes_nothing() {
    let tab = Tab::on(&FEW, &[]);
    for said in ["#design", "12월 네트워크 비용", "Chat", "Tasks", "All apps"] {
        let told = tab.cx.texts();
        assert!(
            told.iter().any(|text| text.contains(said)),
            "{said}: {told:?}"
        );
    }
    assert_eq!(tab.picked(), "lately-chat/design");
    assert!(tab.has("new-tab-app-chat") & tab.has("new-tab-app-pages"));
    assert!(!tab.has("new-tab-app-compute"), "the rest is folded");
    assert!(!tab.has("sidebar-desk"), "it is no second sidebar");
    let kept = tab.cx.host().keys_kept("shape/");
    assert_eq!(
        kept,
        [LATELY],
        "what the sidebar keeps is the sidebar's to write"
    );
}

#[test]
fn a_tab_says_nothing_of_its_apps_before_all_it_orders_them_by_is_read() {
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    cx.host().never::<view::methods::StoreGet>();
    cx.host()
        .stream::<HostRoute>()
        .hold(crate::new_tab::ROUTE.to_owned());
    cx.open::<Sidebar>();
    cx.host().stream::<WatchSlotRail>().send(every_app());
    cx.run_until_parked();
    assert!(cx.find(FIELD).is_some());
    assert!(cx.find("new-tab-app-chat").is_none(), "{:?}", cx.texts());
}

#[test]
fn what_stands_in_a_pane_is_not_offered_again_until_it_is_closed() {
    let mut tab = Tab::on(&FEW, &[(1, "chat", "design")]);
    assert!(!tab.has("lately-chat/design"), "{:?}", tab.cx.texts());
    assert_eq!(tab.picked(), "lately-pages/2");
    tab.windows.send(in_a_tab(&[(1, "pages", "2")]));
    tab.cx.run_until_parked();
    assert_eq!(tab.picked(), "lately-chat/design");
    assert!(!tab.has("lately-pages/2"));
}

#[test]
fn enter_opens_what_was_left_last_and_the_arrows_walk_everything_else() {
    let mut tab = Tab::on(&FEW, &[]);
    tab.cx.simulate_submit(FIELD);
    let last = tab.opened().pop().expect("a link");
    assert!(last.ends_with("chat/design"), "{last}");
    tab.presses(&["down", "down", "down"]);
    assert_eq!(tab.picked(), "lately-forge/programs");
    tab.presses(&["down"]);
    assert_eq!(tab.picked(), "new-tab-app-chat");
    tab.presses(&["right"]);
    assert_eq!(tab.picked(), "new-tab-app-forge");
    tab.presses(&["left", "up"]);
    assert_eq!(tab.picked(), "lately-forge/programs");
    tab.presses(&["down", "down", "down", "down", "down"]);
    assert_eq!(tab.picked(), ALL_APPS, "and it ends there");
}

#[test]
fn all_apps_unfolds_the_rest_and_leaves_the_keys_with_the_field() {
    let mut tab = Tab::on(&FEW, &[]);
    tab.takes_down_the_button_on(ALL_APPS);
    tab.cx.simulate_click(ALL_APPS);
    tab.cx.run_until_parked();
    assert!(tab.has("new-tab-app-compute"), "{:?}", tab.cx.texts());
    assert_eq!(tab.picked(), ALL_APPS);
    tab.presses(&["down"]);
    assert_eq!(
        tab.picked(),
        "new-tab-app-harness",
        "Agents, by name the first"
    );
    tab.cx.simulate_click("new-tab-app-compute");
    let opened = tab.opened().pop().expect("a link");
    assert!(opened.ends_with("/compute"), "{opened}");
}

#[test]
fn the_arrows_keep_to_the_column_they_are_in() {
    let mut tab = Tab::on(&FEW, &[]);
    tab.cx.simulate_click(ALL_APPS);
    tab.cx.run_until_parked();
    let used = ["Chat", "Forge", "Pages", "Tasks"];
    let mut rest = every_app().rows;
    let every = rest.len().to_string();
    assert!(tab.cx.has_text(&every), "{:?}", tab.cx.texts());
    rest.retain(|row| !used.contains(&&*row.label));
    rest.sort_by_key(|row| row.label.to_lowercase());
    let down = rest.len().div_ceil(4);
    assert_ne!(rest.len() % 4, 0, "the last column ends before the others");
    let id = |at: usize| format!("new-tab-app-{}", rest[at].program);
    tab.presses(&["down", "right"]);
    assert_eq!(tab.picked(), id(down), "the second column begins");
    tab.presses(&vec!["down"; down]);
    assert_eq!(tab.picked(), id(2 * down - 1), "and ends");
    tab.presses(&vec!["up"; down]);
    assert_eq!(tab.picked(), ALL_APPS);
    tab.presses(&["up"]);
    assert_eq!(tab.picked(), "new-tab-app-chat");
}

#[test]
fn a_press_on_the_page_leaves_the_keys_with_the_field() {
    let mut tab = Tab::on(&FEW, &[]);
    for pressed in ["new-tab-choices", "new-tab-app-chat"] {
        tab.takes_down_the_button_on(pressed);
    }
    tab.types("cha");
    tab.takes_down_the_button_on("new-tab-choices");
}

#[test]
fn what_is_typed_finds_by_name_and_escape_brings_back_what_stood() {
    let mut tab = Tab::on(&FEW, &[]);
    tab.types("comp");
    assert!(!tab.has("lately-chat/design"));
    assert_eq!(tab.picked(), "found-app-compute");
    tab.types("비용");
    let found = tab.picked();
    assert!(
        found.ends_with("pages/2"),
        "what was left is found: {found}"
    );
    tab.cx.simulate_submit(FIELD);
    assert!(tab.opened()[0].ends_with("pages/2"));
    tab.types("zebra");
    assert!(
        tab.cx.has_text("Nothing matches “zebra”"),
        "{:?}",
        tab.cx.texts()
    );
    tab.presses(&["escape"]);
    assert_eq!(tab.cx.field_text(FIELD).as_deref(), Some(""));
    assert_eq!(tab.picked(), "lately-chat/design");
}

#[test]
fn one_letter_of_a_place_left_lately_finds_it_once_and_the_keys_walk_it_once() {
    fn count(node: &wire::Node, id: &str) -> usize {
        let below = node.children().iter().map(|child| count(child, id));
        usize::from(node.key() == Some(id)) + below.sum::<usize>()
    }
    let left = [
        ("harness", "accounts", "AI accounts", 1),
        ("pages", "4", "AI accounts guide", 2),
    ];
    let mut tab = Tab::on(&left, &[]);
    let mut rail = every_app();
    let agents = rail
        .rows
        .iter_mut()
        .find(|row| row.program == "harness")
        .unwrap();
    agents.places.push(view::methods::SlotPlace {
        route: "accounts".into(),
        icon: "icons/bot.svg".into(),
        name: "AI 계정".into(),
        also: "AI accounts".into(),
    });
    tab.cx.host().stream::<WatchSlotRail>().send(rail);
    tab.cx.run_until_parked();
    let accounts = link("harness", "accounts");
    let id = format!("found-{accounts}");
    for text in [
        "a",
        "i",
        "c",
        "o",
        "u",
        "n",
        "t",
        "s",
        "AI 계정",
        "cou",
        "AI accounts",
    ] {
        tab.types(text);
        assert_eq!(count(tab.cx.root(), &id), 1, "{text}");
    }
    tab.types("☃");
    assert!(!tab.has("new-tab-names"));
    tab.types("accounts");
    assert_eq!(tab.picked(), id);
    tab.presses(&["down"]);
    assert_eq!(tab.picked(), format!("found-{}", link("pages", "4")));
    tab.presses(&["up"]);
    assert_eq!(tab.picked(), id);
    tab.cx.simulate_submit(FIELD);
    assert_eq!(tab.opened(), [accounts]);
}

#[test]
fn what_was_left_is_found_before_its_program_has_answered_and_stands_once_after() {
    let room = found("chat", "design", "design", "", FoundBy::Name);
    let archived = found(
        "chat",
        "old",
        "old design",
        "Archived",
        FoundBy::NamePutAway,
    );
    let file = found("files", "design", "design", "/shared", FoundBy::Name);
    let held = vec![
        ("chat", vec![vec![room, archived]]),
        ("files", vec![vec![file]]),
    ];
    let left = [
        ("pages", "4", "Who decides", 1),
        ("chat", "design", "#design", 2),
        ("chat", "old", "#old design", 30),
    ];
    let mut tab = Tab::finding(held.clone(), &left);
    tab.cx.host().never::<NamedQuery>();
    tab.types("des");
    let called = |tab: &Tab| {
        let texts = tab.cx.texts().into_iter();
        let texts = texts.filter(|text| text.ends_with("design"));
        texts.map(|text| text.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(called(&tab), ["#design", "#old design"]);
    let picked = tab.picked();
    assert_eq!(picked, format!("found-{}", link("chat", "design")));
    answers(&tab.cx.host(), held);
    tab.cx.host().answer_held::<NamedQuery>();
    tab.cx.run_until_parked();
    assert_eq!(called(&tab), ["#design", "#old design", "design"]);
    assert!(!tab.has("new-tab-in-chat"), "the archived one stands above");
    assert_eq!(tab.picked(), picked, "what Enter opens stays");
}

#[test]
fn every_app_that_fits_as_well_stands_before_what_was_left() {
    let mut tab = Tab::on(&[("pages", "4", "Meeting notes", 1)], &[]);
    tab.types("me");
    assert_eq!(tab.picked(), "found-app-members");
    tab.presses(&["down"]);
    let left = tab.picked();
    assert!(left.ends_with("pages/4"), "{left}");
}

#[test]
fn a_wider_pane_sets_more_beside_each_other_and_a_narrow_one_less() {
    let opened: Vec<WasOpen> = FEW.into_iter().chain(MANY).collect();
    let mut tab = Tab::on(&opened, &[]);
    let mut stands = |width: f32, height: f32| {
        tab.cx.simulate_resize(width, height);
        tab.cx.run_until_parked();
        let lately = |(program, item, ..): &&WasOpen| tab.has(&format!("lately-{program}/{item}"));
        let apps = every_app().rows.into_iter();
        let first = apps.filter(|row| tab.has(&format!("new-tab-app-{}", row.program)));
        (opened.iter().filter(lately).count(), first.count())
    };
    assert_eq!(stands(845., 900.), (5, 8), "eight apps are in use");
    assert_eq!(stands(1200., 900.), (10, 8));
    assert_eq!(stands(1800., 1100.), (14, 12));
    assert_eq!(stands(480., 900.), (5, 9));
    assert_eq!(stands(320., 900.), (5, 8));
    assert_eq!(stands(320., 500.), (3, 6));
}

#[test]
fn an_app_nobody_used_stands_first_only_beside_one_in_use_or_while_none_is() {
    let first = |tab: &Tab| {
        let apps = every_app().rows.into_iter().map(|row| row.program);
        let first = apps.filter(|program| tab.has(&format!("new-tab-app-{program}")));
        first.collect::<Vec<String>>()
    };
    let used = ["chat", "forge", "pages", "task"];
    assert_eq!(first(&Tab::on(&FEW, &[])), used);
    let mut first_day = Tab::on(&[], &[]);
    let makers_and_the_first_by_name = ["chat", "harness", "pages", "task"];
    assert_eq!(first(&first_day), makers_and_the_first_by_name);
    let creatables = first_day.cx.host().stream::<WatchSlotCreatables>();
    creatables.send(Creatables::default());
    first_day.cx.run_until_parked();
    assert_eq!(first(&first_day).len(), 12, "all that fit");
}

#[test]
fn new_code_draws_the_tab_as_it_stood() {
    let mut tab = Tab::on(&FEW, &[]);
    tab.cx.simulate_click(ALL_APPS);
    tab.cx.run_until_parked();
    let stood = tab.cx.texts();
    taken_over(&mut tab.cx);
    assert_eq!(tab.cx.texts(), stood);
}

#[test]
fn a_tab_just_opened_is_empty_and_has_the_keys_however_the_last_one_was_left() {
    let mut closed = Tab::on(&FEW, &[]);
    closed.types("comp");
    closed.presses(&["escape"]);
    closed.cx.simulate_click(ALL_APPS);
    closed.cx.run_until_parked();
    assert!(closed.has("new-tab-app-compute"));
    let left = closed.cx.snapshot().expect("its pane keeps its state");
    let tab = Tab::after(Some(&left), &FEW, &[]);
    assert_eq!(tab.cx.focused().and_then(wire::Node::key), Some(FIELD));
    assert!(!tab.has("new-tab-app-compute"), "{:?}", tab.cx.texts());
    assert_eq!(tab.picked(), "lately-chat/design");
}

/// The sidebar of window `here` while the first window has the keys, as `panes` came to stand in front
/// there one after another.
fn fronts(here: u32, panes: &[&str]) -> (TestAppContext, StreamSender<ChainHeads>) {
    let mut cx = TestAppContext::new();
    workspace_host(&cx, &Rc::new(Tree::default()));
    let heads = cx.host().stream::<ChainHeads>();
    let _openings = seated(&mut cx);
    let told = cx.host().stream::<WatchSlotWindows>();
    for pane in panes {
        told.send(windows(here, 1, &[(1, "chat", pane), (2, "chat", "other")]));
        cx.run_until_parked();
    }
    (cx, heads)
}

#[test]
fn what_leaves_the_front_is_written_down_with_its_time_by_the_window_that_files() {
    let (mut cx, heads) = fronts(1, &["a", "b", "c"]);
    heads.send(Head {
        time: NOW,
        ..Head::default()
    });
    cx.run_until_parked();
    let kept: Lately = cx.host().kept(LATELY).expect("what was in front");
    let kept: Vec<(&str, u64)> = kept.iter().map(|left| (&*left.item, left.at)).collect();
    assert_eq!(
        kept,
        [("b", NOW), ("a", NOW), ("x", NOW)],
        "c is still there"
    );
    let (_, heads) = fronts(2, &["a", "b", "c"]);
    assert!(!heads.subscribed(), "the first window's sidebar does");
}

fn drawn(state: &str) -> TestAppContext {
    let opened: Vec<WasOpen> = match state {
        "first" => Vec::new(),
        "few" => FEW.to_vec(),
        _ => FEW.into_iter().chain(MANY).collect(),
    };
    let mut tab = Tab::on(&opened, &[]);
    match state {
        "typed" => tab.types("co"),
        "nothing" => tab.types("zebra"),
        "unfolded" => tab.cx.simulate_click(ALL_APPS),
        "korean" => tab.cx.simulate_locale(&["ko"]),
        _ => {}
    }
    tab.cx.run_until_parked();
    tab.cx
}

const fn tab(name: &'static str, state: &'static str, width: u32, height: u32) -> Screen {
    Screen {
        name,
        state,
        width,
        height,
        touch: false,
    }
}

const SCREENS: [Screen; 14] = [
    tab("845", "many", 845, 900),
    tab("320", "many", 320, 900),
    tab("480", "many", 480, 900),
    tab("1200", "many", 1200, 900),
    tab("1800", "many", 1800, 1100),
    tab("short", "many", 845, 420),
    tab("few", "few", 845, 900),
    tab("first", "first", 845, 900),
    tab("typed", "typed", 845, 900),
    tab("typed-320", "typed", 320, 900),
    tab("nothing", "nothing", 845, 900),
    tab("unfolded", "unfolded", 845, 900),
    tab("unfolded-320", "unfolded", 320, 900),
    tab("korean", "korean", 845, 900),
];

#[test]
fn screens_of_an_empty_tab() {
    export_screens("sidebar-new-tab", &SCREENS, drawn);
}
