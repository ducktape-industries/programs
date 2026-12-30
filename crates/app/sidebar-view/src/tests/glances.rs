//! What an app says of itself: beside its name among the apps last opened and, under a finger, on Desk,
//! asked of the program by its own schema. And those apps themselves: which stand on top, in which
//! places, when they move, and that they are there when the sidebar starts again.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::glance::{Glance, GlanceMark, Glances, LinkGlances};
use view::methods::{BlobSection, Call, HostVisible, NamedQuery, Sectioned};
use view::wire::Node;

use super::phone::{hold, phone, tap, turned_to};
use super::*;

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(super) enum Does {
    Nothing,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Asks {
    Other(u8),
    LinkGlances(LinkGlances),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Answers {
    Other(u8),
    LinkGlances(Glances),
}

/// A program that says what stands in it now, and one that has no such query.
struct Says;
pub(super) struct Quiet;

impl program::Program for Says {
    const NAME: &'static str = "says";
    type Op = Does;
    type Query = Asks;
    type Reply = Answers;
    const TABLES: &'static [program::schema::Table] = &[];

    fn query(_: &program::QueryCtx, _: Asks) -> Result<Answers, program::Error> {
        Ok(Answers::Other(0))
    }
}

impl program::Program for Quiet {
    const NAME: &'static str = "quiet";
    type Op = Does;
    type Query = u8;
    type Reply = u8;
    const TABLES: &'static [program::schema::Table] = &[];

    fn query(_: &program::QueryCtx, asked: u8) -> Result<u8, program::Error> {
        Ok(asked)
    }
}

const SAYS: [u8; 32] = [0xa1; 32];
const QUIET: [u8; 32] = [0xa2; 32];

pub(super) fn says(words: &str, mark: GlanceMark, who: &[u64]) -> Glance {
    Glance {
        words: words.into(),
        mark,
        who: who.to_vec(),
    }
}

fn runs(program: String, said: &[(&'static str, Glance)]) -> programs_role::Entry {
    let code = match said.iter().any(|(one, _)| *one == program) {
        true => SAYS,
        false => QUIET,
    };
    programs_role::Entry {
        program,
        code: BlobId::Sha256(code),
        params: Vec::new(),
    }
}

/// Every program's code is read by its schema, and those of `said` answer with it.
fn answers_glances(cx: &TestAppContext, said: Vec<(&'static str, Glance)>) {
    cx.host().handle::<BlobSection>(|ask| {
        let interface = match ask.id.contains(&abi::hex(&SAYS)) {
            true => program::schema::interface::<Says>(),
            false => program::schema::interface::<Quiet>(),
        };
        Ok(Some(Sectioned {
            section: Some(abi::encode(&interface)),
        }))
    });
    cx.host().handle::<NamedQuery>(move |call: Call| {
        let Ok(Asks::LinkGlances(asked)) = abi::decode(&call.body) else {
            panic!("{} is asked for its glance alone", call.target);
        };
        let of = said.iter().find(|(program, _)| *program == call.target);
        let (_, glance) = of.expect("a program that has the query");
        let items = (asked.paths.into_iter())
            .map(|path| {
                let glance = path.is_empty().then(|| Open::of(glance));
                (path, glance)
            })
            .collect();
        Ok(abi::encode(&Answers::LinkGlances(Glances {
            height: 1,
            items,
            next: None,
        })))
    });
}

fn told(cx: &TestAppContext, said: &[(&'static str, Glance)]) {
    let running = said.to_vec();
    cx.host().handle::<Asked<Programs>>(move |query| {
        Ok(match query {
            programs_role::Query::Program(program) => programs_role::Reply::Program {
                height: 1,
                entry: Some(runs(program, &running)),
            },
            programs_role::Query::Roster => programs_role::Reply::Roster {
                height: 1,
                programs: Vec::new(),
                views: Vec::new(),
            },
            programs_role::Query::Renames(_) => programs_role::Reply::Renames(Vec::new()),
            programs_role::Query::Names { names, .. } => programs_role::mock::held(names, None),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    answers_glances(cx, said.to_vec());
}

fn waits_on_you() -> [(&'static str, Glance); 1] {
    [("chat", says("2 wait on you", GlanceMark::Due, &[]))]
}

/// The apps that stand in a part of the screen, in the order they are drawn.
pub(super) fn apps_in(cx: &TestAppContext, part: &str) -> Vec<String> {
    fn within(node: &Node, apps: &mut Vec<String>) {
        let app = node.key().and_then(|key| key.strip_prefix("app-"));
        apps.extend(app.map(str::to_owned));
        node.children().iter().for_each(|held| within(held, apps));
    }
    let mut apps = Vec::new();
    if let Some(part) = cx.find(part) {
        within(part, &mut apps);
    }
    apps
}

/// The share of its line each app on top takes, line by line.
fn shares(cx: &TestAppContext) -> Vec<Vec<Option<view::Length>>> {
    let top = cx.find("apps-recent").expect("the apps on top");
    let share = |side: &Node| {
        let style = side.style().expect("a side's style");
        cx.styles()[style].size.width
    };
    (top.children().iter().skip(1))
        .map(|line| line.children().iter().map(share).collect())
        .collect()
}

fn times(cx: &TestAppContext, text: &str) -> usize {
    cx.texts().iter().filter(|shown| *shown == text).count()
}

#[test]
fn an_app_opened_from_resources_stands_on_top_with_what_it_says_and_nowhere_below() {
    let Workspace { mut cx, .. } = phone();
    let chat = Network::of(&cx, &["chat"], &[]);
    chat.lists("chat", rooms(&["general"]));
    chat.glances(waits_on_you().to_vec());
    cx.run_until_parked();
    turned_to(&mut cx, "resources");
    assert!(cx.find("apps-recent").is_none(), "nothing was opened yet");
    assert_eq!(apps_in(&cx, "apps"), ["chat", "forge"]);
    assert!(!cx.has_text("2 wait on you"), "said on top alone");

    tap(&mut cx, "app-chat");
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(apps_in(&cx, "apps-recent"), ["chat"]);
    assert_eq!(apps_in(&cx, "apps"), ["forge"]);
    assert_eq!(times(&cx, "Chat"), 1, "{:?}", cx.texts());
    assert!(cx.has_text("2 wait on you"), "{:?}", cx.texts());
    let whole = Some(view::Length::from(view::relative(1.)));
    assert_eq!(shares(&cx), [[whole]], "one app leaves no hole beside it");

    tap(&mut cx, "app-forge");
    tap(&mut cx, "app-chat");
    cx.simulate_back();
    cx.run_until_parked();
    let places = apps_in(&cx, "apps-recent");
    assert_eq!(places, ["chat", "forge"], "an app opened again stays put");
    let half = Some(view::Length::from(view::relative(0.5)));
    assert_eq!(shares(&cx), [[half, half]]);
    assert!(cx.find("apps").is_none(), "nothing is left below");
}

#[test]
fn an_app_put_on_desk_or_opened_elsewhere_is_not_one_last_opened() {
    let Workspace { mut cx, .. } = phone();
    turned_to(&mut cx, "resources");
    tap(&mut cx, "apps-put");
    tap(&mut cx, "app-forge");
    tap(&mut cx, "apps-put");
    turned_to(&mut cx, "desk");
    tap(&mut cx, &format!("row-{}", open_key("forge", "")));
    turned_to(&mut cx, "resources");
    assert!(cx.find("apps-recent").is_none(), "{:?}", cx.texts());
    hold(&mut cx, "app-forge");
    tap(&mut cx, "sidebar-menu/open");
    assert_eq!(apps_in(&cx, "apps-recent"), ["forge"]);
}

#[test]
fn the_apps_last_opened_are_there_when_the_sidebar_starts_again() {
    let tree = Rc::new(Tree::default());
    let starts = |cx: &mut TestAppContext| {
        cx.open::<Sidebar>();
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
        cx.host().stream::<WatchSlotRail>().send(chat_on_the_rail());
        turned_to(cx, "resources");
    };
    let mut first = TestAppContext::new();
    workspace_host(&first, &tree);
    starts(&mut first);
    tap(&mut first, "app-forge");
    let mut again = on_the_same_device(&first, &tree);
    starts(&mut again);
    assert_eq!(apps_in(&again, "apps-recent"), ["forge"]);
    assert_eq!(apps_in(&again, "apps"), ["chat"]);
}

#[test]
fn an_app_on_desk_says_what_stands_in_it_where_it_said_app() {
    let Workspace { mut cx, .. } = phone();
    told(&cx, &waits_on_you());
    turned_to(&mut cx, "resources");
    tap(&mut cx, "apps-put");
    tap(&mut cx, "app-chat");
    tap(&mut cx, "app-forge");
    turned_to(&mut cx, "desk");
    assert!(cx.has_text("2 wait on you"), "{:?}", cx.texts());
    assert_eq!(times(&cx, "App"), 1, "Forge has nothing to say");
    let described = |app: &str| {
        let row = cx.interactivity(&format!("row-{}", open_key(app, "")));
        row.aria.description.clone().map(|said| said.to_string())
    };
    assert_eq!(described("chat").as_deref(), Some("App, 2 wait on you"));
    assert_eq!(described("forge").as_deref(), Some("App"));
}

#[test]
fn a_computer_shows_what_an_app_says_on_top_of_resources_and_nowhere_on_desk() {
    let Workspace { mut cx, .. } = notes_filed();
    told(&cx, &waits_on_you());
    for pressed in ["mode-resources", "apps-put", "app-chat", "apps-put"] {
        cx.simulate_click(pressed);
        cx.run_until_parked();
    }
    let row = format!("row-{}", open_key("chat", ""));
    let said_on_desk = |cx: &TestAppContext| {
        let said = cx.interactivity(&row).aria.description.as_ref();
        said.map(|said| said.to_string())
    };
    assert_eq!(said_on_desk(&cx).as_deref(), Some("App"));
    let asked = cx.host().requests::<NamedQuery>().into_iter();
    let of_chat = asked.filter(|call| call.target == "chat").count();
    assert_eq!(of_chat, 0, "nothing draws it yet");

    cx.simulate_click("app-chat");
    cx.run_until_parked();
    assert_eq!(apps_in(&cx, "apps-recent"), ["chat"]);
    assert_eq!(times(&cx, "2 wait on you"), 1, "{:?}", cx.texts());
    assert_eq!(said_on_desk(&cx).as_deref(), Some("App"));
    cx.simulate_click("mode-workspace");
    cx.run_until_parked();
    assert!(!cx.has_text("2 wait on you"), "{:?}", cx.texts());
}

#[test]
fn the_apps_on_top_move_only_once_the_pointer_has_left_them() {
    let Workspace { mut cx, .. } = notes_filed();
    cx.simulate_click("mode-resources");
    cx.simulate_hover("sidebar", true);
    cx.run_until_parked();
    cx.simulate_click("app-forge");
    cx.run_until_parked();
    assert!(cx.find("apps-recent").is_none(), "it stays under the hand");
    assert_eq!(apps_in(&cx, "apps"), ["chat", "forge"]);
    cx.simulate_hover("sidebar", false);
    cx.run_until_parked();
    assert_eq!(apps_in(&cx, "apps-recent"), ["forge"]);
    assert_eq!(apps_in(&cx, "apps"), ["chat"]);
}

#[test]
fn on_a_phone_an_opened_app_keeps_its_place_until_its_page_covers_the_apps() {
    let Workspace { mut cx, .. } = phone();
    let shown = |cx: &mut TestAppContext, on_screen: bool| {
        cx.host().stream::<HostVisible>().send(on_screen);
        cx.run_until_parked();
    };
    turned_to(&mut cx, "resources");
    shown(&mut cx, true);
    tap(&mut cx, "app-forge");
    assert!(cx.find("apps-recent").is_none(), "its page is on the way");
    assert_eq!(apps_in(&cx, "apps"), ["chat", "forge"]);
    for on_screen in [false, true] {
        shown(&mut cx, on_screen);
        assert_eq!(apps_in(&cx, "apps-recent"), ["forge"]);
        assert_eq!(apps_in(&cx, "apps"), ["chat"]);
    }
}
