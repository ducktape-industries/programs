//! Finding by name in programs the sidebar knows only by their schemas: under a finger, and for the
//! app's search by the notifier.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::PageResponse;
use store::found::{Found, FoundBy, FoundLink, LinksFound};
use view::methods::{
    self, BlobManifest, BlobSection, Call, HostMethods, HostPage, HostPages, HostSession, HostShow,
    Hosted, LinkPlace, Method as _, NamedQuery, Place, Sectioned, Session, SetSlotFound, SlotAsk,
    SlotFound, SlotPlace, SlotTyped, WatchHostPages, WatchSlotTyped,
};
use view::testing::{FakeHost, StreamSender, TestNotifier};

use super::glances::{Does, Quiet};
use super::phone::{covered, phone, tap};
use super::*;
use crate::SidebarNotices;

const CHAIN: &str = "testnet#0a1b2c3d";
const FINDS: [u8; 32] = [0xb1; 32];
const STILL: [u8; 32] = [0xb2; 32];

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Asks {
    Other(u8),
    LinksFound(LinksFound),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Answers {
    Other(u8),
    LinksFound(Found),
}

/// A program that finds what it holds.
struct Finds;

impl program::Program for Finds {
    const NAME: &'static str = "finds";
    type Op = Does;
    type Query = Asks;
    type Reply = Answers;
    const TABLES: &'static [program::schema::Table] = &[];

    fn query(_: &program::QueryCtx, _: Asks) -> Result<Answers, program::Error> {
        Ok(Answers::Other(0))
    }
}

/// What each program holds, in the pages it answers.
pub(super) type Held = Vec<(&'static str, Vec<Vec<FoundLink>>)>;

pub(super) fn network_finds(host: &FakeHost, held: Held) {
    let entry = |program: &str, code| programs_role::Entry {
        program: program.to_owned(),
        code: BlobId::Sha256(code),
        params: Vec::new(),
    };
    let finders = held.iter().map(|(program, _)| entry(program, FINDS));
    let running: Vec<programs_role::Entry> = finders.chain([entry("guild/still", STILL)]).collect();
    host.handle::<Asked<Programs>>(move |query| {
        Ok(match query {
            programs_role::Query::Roster => programs_role::Reply::Roster {
                height: 1,
                programs: running.clone(),
                views: Vec::new(),
            },
            programs_role::Query::Renames(_) => programs_role::Reply::Renames(Vec::new()),
            programs_role::Query::Program(program) => programs_role::Reply::Program {
                height: 1,
                entry: running.iter().find(|one| one.program == program).cloned(),
            },
            programs_role::Query::Names { names, .. } => programs_role::mock::held(names, None),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    host.handle::<BlobSection>(|ask| {
        let interface = match ask.id.contains(&abi::hex(&FINDS)) {
            true => program::schema::interface::<Finds>(),
            false => program::schema::interface::<Quiet>(),
        };
        Ok(Some(Sectioned {
            section: Some(abi::encode(&interface)),
        }))
    });
    host.handle::<BlobManifest>(|_| Ok(None));
    answers(host, held);
    host.answer_held::<Asked<Programs>>();
}

pub(super) fn answers(host: &FakeHost, held: Held) {
    host.handle::<NamedQuery>(move |call: Call| Ok(answer(&held, &call)));
}

fn answer(held: &Held, call: &Call) -> Vec<u8> {
    let Ok(Asks::LinksFound(asked)) = abi::decode(&call.body) else {
        panic!("{} is asked what it finds alone", call.target);
    };
    let of = held.iter().find(|(program, _)| *program == call.target);
    let (_, pages) = of.expect("a program that finds");
    let at = asked.page.after.map_or(0, |after| usize::from(after[0]));
    let typed = words::fold(&asked.text);
    let holds = |link: &&FoundLink| words::fold(&link.name).contains(&typed);
    let items = pages[at].iter().filter(holds).cloned();
    let next = (at + 1 < pages.len()).then(|| vec![at as u8 + 1]);
    abi::encode(&Answers::LinksFound(PageResponse {
        height: 1,
        items: items.map(Open::from).collect(),
        next,
    }))
}

pub(super) fn link(program: &str, item: &str) -> String {
    ducklink::mint(CHAIN, program, &[item]).expect("a link")
}

pub(super) fn found(program: &str, item: &str, name: &str, beside: &str, by: FoundBy) -> FoundLink {
    FoundLink {
        address: ducklink::path(program, &[item]).expect("an address"),
        name: name.into(),
        beside: beside.into(),
        by,
    }
}

fn harbors() -> Held {
    let notes = vec![
        found("guild/notes", "7", "The harbor", "", FoundBy::Name),
        found("guild/notes", "9", "harbor lights", "Dusk", FoundBy::Words),
    ];
    let room = found("guild/rooms", "h", "harbor", "Direct", FoundBy::Name);
    vec![
        ("guild/notes", vec![Vec::new(), notes]),
        ("guild/rooms", vec![vec![room]]),
    ]
}

pub(super) fn looking() -> TestAppContext {
    looking_at(harbors())
}

fn looking_at(held: Held) -> TestAppContext {
    let Workspace { mut cx, .. } = phone();
    let mut rail = chat_on_the_rail();
    rail.rows[1].places = vec![SlotPlace {
        route: "invites".into(),
        icon: "icons/user-plus.svg".into(),
        name: "Invites".into(),
        also: String::new(),
    }];
    let guild = [("guild/notes", "Notes"), ("guild/rooms", "Rooms")];
    rail.rows.extend(guild.map(|(program, label)| SlotRow {
        program: program.into(),
        label: label.into(),
        ..SlotRow::default()
    }));
    cx.host().stream::<WatchSlotRail>().send(rail);
    network_finds(&cx.host(), held);
    cx.run_until_parked();
    tap(&mut cx, "sidebar-find");
    cx
}

pub(super) fn types(cx: &mut TestAppContext, text: &str) {
    cx.simulate_input("sidebar-find-text", text);
    cx.run_until_parked();
}

pub(super) fn rows_in(cx: &TestAppContext, part: &str) -> Vec<String> {
    let rows = cx.find(part).map(|part| part.children().to_vec());
    let ids = rows.into_iter().flatten().filter_map(|row| {
        let id = row.key()?;
        (!id.ends_with("-head")).then(|| id.to_owned())
    });
    ids.collect()
}

fn row(program: &str, item: &str) -> String {
    format!("found-{}", link(program, item))
}

#[test]
fn what_a_program_the_sidebar_never_heard_of_holds_is_found_by_name_and_then_by_what_it_says() {
    let mut cx = looking();
    types(&mut cx, "Harb");
    let called = [row("guild/rooms", "h"), row("guild/notes", "7")];
    assert_eq!(rows_in(&cx, "found-names"), called, "the best fit first");
    let says = [row("guild/notes", "9")];
    assert_eq!(rows_in(&cx, "found-in-guild/notes"), says);
    for text in ["Rooms \u{b7} Direct", "harbor lights", "Dusk"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    covered(&mut cx);
    let still = rows_in(&cx, "found-names");
    assert_eq!(still, called, "nothing found was opened yet");
    tap(&mut cx, &called[0]);
    let opened = cx.host().visited(LinkPlace::Here);
    assert_eq!(opened, [link("guild/rooms", "h")]);
    covered(&mut cx);
    assert!(
        cx.find("sidebar-find-text").is_none(),
        "what it was for is open"
    );
}

#[test]
fn what_one_program_finds_of_another_stands_once_by_its_own_program_or_with_who_keeps_the_words() {
    let in_folders = vec![
        found("guild/rooms", "a", "Harbor / all", "", FoundBy::Name),
        found("guild/rooms", "h", "Old harbor / harbor", "", FoundBy::Name),
    ];
    let mut held = harbors();
    let said = found("guild/rooms", "s", "harbor, he said", "", FoundBy::Words);
    held[0].1[1].push(said);
    held.push(("guild/shelves", vec![in_folders]));
    let mut cx = looking_at(held);
    types(&mut cx, "Harb");
    let called = [
        row("guild/rooms", "h"),
        row("guild/rooms", "a"),
        row("guild/notes", "7"),
    ];
    assert_eq!(rows_in(&cx, "found-names"), called);
    let says = [row("guild/notes", "9"), row("guild/rooms", "s")];
    assert_eq!(rows_in(&cx, "found-in-guild/notes"), says);
    assert!(cx.has_text("Harbor / all"), "{:?}", cx.texts());
    for text in ["Shelves", "Old harbor / harbor"] {
        assert!(!cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    tap(&mut cx, &called[1]);
    let opened = cx.host().visited(LinkPlace::Here);
    assert_eq!(opened, [link("guild/rooms", "a")]);
}

#[test]
fn what_is_put_away_stands_with_the_names_where_it_begins_as_typed_and_else_below_all_the_rest() {
    let away =
        |item: &str, name: &str| found("guild/rooms", item, name, "Archived", FoundBy::NamePutAway);
    let mut held = harbors();
    held[1].1[0].extend([away("was", "Harbor"), away("old", "The old harbor")]);
    let mut cx = looking_at(held);
    types(&mut cx, "Harb");
    let called = [
        row("guild/rooms", "h"),
        row("guild/rooms", "was"),
        row("guild/notes", "7"),
    ];
    assert_eq!(rows_in(&cx, "found-names"), called);
    assert!(cx.has_text("Rooms \u{b7} Archived"), "{:?}", cx.texts());
    let sections = rows_in(&cx, "phone-found");
    let sections: Vec<&str> = sections.iter().map(String::as_str).collect();
    let stand = [
        "found-names",
        "found-in-guild/notes",
        "found-in-guild/rooms",
    ];
    assert_eq!(sections, stand);
    let below = rows_in(&cx, "found-in-guild/rooms");
    assert_eq!(below, [row("guild/rooms", "old")]);
}

#[test]
fn what_was_found_stands_until_something_is_found_for_the_next_letter() {
    let mut cx = looking();
    types(&mut cx, "the harbor");
    let called = rows_in(&cx, "found-names");
    assert_eq!(called, [row("guild/notes", "7")]);
    cx.host().never::<NamedQuery>();
    types(&mut cx, "harbor l");
    assert_eq!(rows_in(&cx, "found-names"), called);
    answers(&cx.host(), harbors());
    cx.host().answer_held::<NamedQuery>();
    cx.run_until_parked();
    assert_eq!(rows_in(&cx, "found-names"), Vec::<String>::new());
    assert_eq!(rows_in(&cx, "found-in-guild/notes").len(), 1);
}

#[test]
fn what_fits_the_next_letter_stands_for_it_while_one_program_has_answered_and_another_has_not() {
    let mut cx = looking();
    types(&mut cx, "harb");
    let called = [row("guild/rooms", "h"), row("guild/notes", "7")];
    let says = [row("guild/notes", "9")];
    let stands = |cx: &TestAppContext, called: &[String]| {
        assert_eq!(rows_in(cx, "found-names"), called);
        assert_eq!(rows_in(cx, "found-in-guild/notes"), says);
    };
    stands(&cx, &called);
    let held = harbors();
    cx.host().handle_or_hold::<NamedQuery>(move |call: Call| {
        (call.target == "guild/rooms").then(|| Ok(answer(&held, &call)))
    });
    types(&mut cx, "harbor");
    stands(&cx, &called);
    types(&mut cx, "harbor l");
    stands(&cx, &[]);
}

#[test]
fn nothing_is_said_to_match_only_once_every_program_that_finds_has_answered() {
    let mut cx = looking();
    cx.host().never::<NamedQuery>();
    types(&mut cx, "zebra");
    assert!(cx.is_reading("Searching"), "{:?}", cx.texts());
    answers(&cx.host(), harbors());
    cx.host().answer_held::<NamedQuery>();
    cx.run_until_parked();
    assert!(cx.has_text("Nothing matches “zebra”"), "{:?}", cx.texts());
    cx.host()
        .refuse::<NamedQuery>("wrong_state", "its index is still written");
    types(&mut cx, "zebras");
    assert!(
        cx.has_text("Some of it could not be searched."),
        "{:?}",
        cx.texts()
    );
    assert!(!cx.texts().iter().any(|s| s.starts_with("Nothing matches")));
}

#[test]
fn only_the_last_empty_answer_stands_while_the_next_letter_is_read() {
    let hall = found("guild/notes", "7", "The hall", "", FoundBy::Name);
    let held = vec![("guild/notes", vec![vec![hall]])];
    let mut cx = looking_at(held.clone());
    types(&mut cx, "the harb");
    let first = "Nothing matches “the harb”";
    assert!(cx.has_text(first));
    cx.host().never::<NamedQuery>();
    types(&mut cx, "the harbo");
    assert!(cx.has_text(first));
    assert!(!cx.is_reading("Searching"));
    assert!(!cx.has_text("Nothing matches “the harbo”"));
    cx.simulate_locale(&["ko-KR"]);
    cx.run_until_parked();
    assert!(cx.has_text("“the harb” 검색 결과가 없습니다"));
    cx.simulate_locale(&["en-GB"]);
    cx.run_until_parked();
    answers(&cx.host(), held.clone());
    cx.host().answer_held::<NamedQuery>();
    cx.run_until_parked();
    assert!(cx.has_text("Nothing matches “the harbo”"));
    types(&mut cx, "the harbor");
    cx.host().never::<NamedQuery>();
    types(&mut cx, "the ha");
    assert!(cx.has_text("Nothing matches “the harbor”"));
    answers(&cx.host(), held);
    cx.host().answer_held::<NamedQuery>();
    cx.run_until_parked();
    assert_eq!(rows_in(&cx, "found-names"), [row("guild/notes", "7")]);
    assert!(cx.find("found-says").is_none());
}

#[test]
fn a_long_answer_wraps_and_does_not_follow_a_new_search_or_reader() {
    let text = "the harbor is quiet tonight ".repeat(5);
    let line = format!("Nothing matches “{}”", text.trim());
    let mut cx = looking();
    cx.simulate_resize(320., 568.);
    types(&mut cx, &text);
    assert!(cx.has_text(&line));
    assert!(!cx.cut().contains(&line));
    types(&mut cx, "");
    assert!(!cx.has_text(&line));
    cx.host().never::<NamedQuery>();
    types(&mut cx, "zebra");
    assert!(cx.is_reading("Searching"));
    answers(&cx.host(), harbors());
    cx.host().answer_held::<NamedQuery>();
    cx.run_until_parked();
    assert!(cx.has_text("Nothing matches “zebra”"));
    cx.simulate_back();
    cx.run_until_parked();
    tap(&mut cx, "sidebar-find");
    types(&mut cx, "zebras");
    assert!(cx.has_text("Nothing matches “zebras”"));
    cx.host().never::<NamedQuery>();
    types(&mut cx, "zebrasx");
    let session = cx.host().stream::<HostSession>();
    session.send(Session {
        chain_id: CHAIN.into(),
        account: Some(7),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.find("found-says").is_none());
    session.send(Session {
        chain_id: "another#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.find("sidebar-find-text").is_none());
}

#[test]
fn a_local_hit_is_not_an_empty_answer_even_when_no_program_found_it() {
    let mut cx = looking();
    types(&mut cx, "invite");
    assert_eq!(rows_in(&cx, "found-names"), [row("forge", "invites")]);
    cx.host().never::<NamedQuery>();
    types(&mut cx, "invitez");
    assert!(cx.is_reading("Searching"));
    assert!(cx.find("found-says").is_none());
}

#[test]
fn a_place_also_listed_on_desk_has_one_row_under_a_finger() {
    let mut phone = phone();
    let mut rail = chat_on_the_rail();
    rail.rows[0].places.push(SlotPlace {
        route: "invites".into(),
        icon: "icons/user-plus.svg".into(),
        name: "초대".into(),
        also: "Invites".into(),
    });
    phone.cx.host().stream::<WatchSlotRail>().send(rail);
    super::phone::on_desk(&mut phone, &["invites"]);
    let cx = &mut phone.cx;
    tap(cx, "sidebar-find");
    let id = row("chat", "invites");
    for text in ["초대", "Invites", "nvi"] {
        types(cx, text);
        assert_eq!(rows_in(cx, "found-names"), [id.as_str()], "{text}");
    }
    tap(cx, &id);
    assert_eq!(
        cx.host().visited(LinkPlace::Here),
        [link("chat", "invites")]
    );
}

#[test]
fn the_best_name_wins_once_over_a_place_and_repeated_answers_in_both_sections() {
    let name = found("forge", "invites", "Vitals", "", FoundBy::Name);
    let words = found("forge", "invites", "Vitals mentioned", "", FoundBy::Words);
    let held = vec![
        ("guild/notes", vec![vec![words.clone(), name.clone(), name]]),
        ("guild/rooms", vec![vec![words]]),
    ];
    let mut cx = looking_at(held.clone());
    cx.host().never::<NamedQuery>();
    types(&mut cx, "vit");
    let one = [row("forge", "invites")];
    assert_eq!(rows_in(&cx, "found-names"), one);
    assert!(cx.has_text("Invites"));
    answers(&cx.host(), held);
    cx.host().answer_held::<NamedQuery>();
    cx.run_until_parked();
    assert_eq!(rows_in(&cx, "found-names"), one);
    assert!(cx.has_text("Vitals"));
    assert!(cx.find("found-in-guild/notes").is_none());
    assert!(cx.find("found-in-guild/rooms").is_none());
}

#[test]
fn repeated_app_and_page_keys_each_stand_once_even_when_they_share_a_name() {
    let mut cx = looking();
    let app = SlotRow {
        program: "forge".into(),
        label: "Forge".into(),
        ..SlotRow::default()
    };
    types(&mut cx, "Forge");
    cx.host().stream::<WatchSlotRail>().send(SlotRail {
        rows: vec![app.clone(), app],
    });
    let page = HostPage {
        key: "forge".into(),
        name: "Forge".into(),
        beside: String::new(),
    };
    cx.host().stream::<WatchHostPages>().send(HostPages {
        pages: vec![page.clone(), page],
    });
    cx.run_until_parked();
    assert_eq!(
        rows_in(&cx, "found-names"),
        ["found-app-forge", "found-page-forge"]
    );
}

#[test]
fn the_apps_own_pages_and_a_place_in_an_app_are_found_with_the_rest() {
    let mut cx = looking();
    cx.host().stream::<WatchHostPages>().send(HostPages {
        pages: vec![HostPage {
            key: "appearance".into(),
            name: "Appearance".into(),
            beside: "Theme, dark mode".into(),
        }],
    });
    cx.run_until_parked();
    types(&mut cx, "dark");
    assert_eq!(rows_in(&cx, "found-names"), ["found-page-appearance"]);
    tap(&mut cx, "found-page-appearance");
    let shown = cx.host().requests::<HostShow>();
    assert_eq!(shown, [Place::Page("appearance".into())]);
    covered(&mut cx);
    tap(&mut cx, "sidebar-find");
    types(&mut cx, "invite");
    assert_eq!(rows_in(&cx, "found-names"), [row("forge", "invites")]);
}

#[test]
fn an_app_and_a_place_in_it_are_found_by_the_name_drawn_and_by_the_english_one() {
    let mut cx = looking();
    let forge = SlotRow {
        program: "forge".into(),
        label: "저장소".into(),
        also: "Forge".into(),
        places: vec![SlotPlace {
            route: "invites".into(),
            icon: "icons/user-plus.svg".into(),
            name: "초대".into(),
            also: "Invites".into(),
        }],
        ..SlotRow::default()
    };
    let rail = SlotRail { rows: vec![forge] };
    cx.host().stream::<WatchSlotRail>().send(rail);
    cx.run_until_parked();
    let (app, place) = ("found-app-forge".to_owned(), row("forge", "invites"));
    for (text, found) in [
        ("저장", &app),
        ("forge", &app),
        ("초대", &place),
        ("invite", &place),
    ] {
        types(&mut cx, text);
        assert_eq!(rows_in(&cx, "found-names"), [found.as_str()], "{text}");
    }
}

#[test]
fn much_a_network_holds_buries_no_page_of_the_apps_own() {
    let mut cx = looking();
    let page = |key: &str, name: &str, beside: &str| HostPage {
        key: key.into(),
        name: name.into(),
        beside: beside.into(),
    };
    cx.host().stream::<WatchHostPages>().send(HostPages {
        pages: vec![
            page("recovery", "Make recovery words", ""),
            page("appearance", "Appearance", "Theme, dark mode"),
        ],
    });
    let named = |item: &str, name: &str| found("guild/notes", item, name, "", FoundBy::Name);
    let much = |name: &str| {
        (1..=4)
            .map(|nth| named(&format!("{name}-{nth}"), &format!("{name} {nth}")))
            .collect::<Vec<_>>()
    };
    let notes = [much("recovery"), much("in the dark")].concat();
    answers(
        &cx.host(),
        vec![
            ("guild/notes", vec![notes]),
            ("guild/rooms", vec![Vec::new()]),
        ],
    );
    cx.run_until_parked();
    for (text, page) in [
        ("recovery", "found-page-recovery"),
        ("dark", "found-page-appearance"),
    ] {
        types(&mut cx, text);
        let rows = rows_in(&cx, "found-names");
        assert_eq!(rows.len(), 5, "{text}: {rows:?}");
        assert_eq!(rows[0], page, "{text}: {rows:?}");
    }
}

#[test]
fn an_app_that_names_no_pages_of_its_own_is_asked_for_none_and_is_not_called_older() {
    let Workspace { mut cx, .. } = phone();
    let listed = (methods::ALL.iter()).filter(|kind| **kind != WatchHostPages::KIND);
    let older = Hosted {
        level: view::wire::SLOT_FOUND_LEVEL - 1,
        kinds: listed.map(|kind| (*kind).to_owned()).collect(),
    };
    cx.host().refuse_unlisted(&older);
    cx.host().handle::<HostMethods>(move |()| Ok(older.clone()));
    tap(&mut cx, "sidebar-find");
    assert!(cx.find("sidebar-find-text").is_some());
    assert!(cx.host().requests::<WatchHostPages>().is_empty());
    assert!(cx.find("older-host").is_none(), "{:?}", cx.texts());
}

type Notified = (
    TestNotifier<SidebarNotices>,
    FakeHost,
    StreamSender<WatchSlotTyped>,
);

fn notified() -> Notified {
    let mut cx = TestNotifier::<SidebarNotices>::new();
    let host = cx.host();
    network_finds(&host, harbors());
    let typed = host.stream::<WatchSlotTyped>();
    let sessions = host.stream::<HostSession>();
    cx.start();
    sessions.send(Session {
        connected: true,
        chain_id: CHAIN.into(),
        ..Session::default()
    });
    (cx, host, typed)
}

#[test]
fn an_ask_is_answered_once_and_whole_beside_what_is_typed_and_a_later_one_of_the_same_text_too() {
    let (mut cx, host, typed) = notified();
    let mut looks = |text: &str, ask: u64| {
        typed.send(SlotTyped {
            text: text.into(),
            asks: vec![SlotAsk {
                id: ask,
                text: "the".into(),
            }],
        });
        cx.run_until_parked();
    };
    let told = |ask: Option<u64>| {
        let found = host.requests::<SetSlotFound>().into_iter();
        found.filter(|found| found.ask == ask).collect::<Vec<_>>()
    };
    host.never::<NamedQuery>();
    looks("harbor", 4);
    assert!(told(Some(4)).is_empty(), "not all have answered");
    answers(&host, harbors());
    host.answer_held::<NamedQuery>();
    looks("harbor", 4);
    let answered = told(Some(4));
    let [found] = &answered[..] else {
        panic!("one answer: {answered:?}");
    };
    let titles: Vec<&str> = found.rows.iter().map(|row| row.title.as_str()).collect();
    assert_eq!(titles, ["The harbor"]);
    assert_eq!((found.text.as_str(), found.searching), ("the", false));
    let typed_for = told(None).pop().expect("what is typed is found too");
    assert_eq!(
        (typed_for.text.as_str(), typed_for.rows.len()),
        ("harbor", 3)
    );

    looks("", 4);
    assert_eq!(told(Some(4)).len(), 1);
    looks("", 5);
    assert_eq!(told(Some(5)).len(), 1);
}

#[test]
fn the_notifier_finds_for_the_apps_search_and_reads_no_schema_until_something_is_typed() {
    let (mut cx, host, typed) = notified();
    typed.send(SlotTyped::default());
    cx.run_until_parked();
    assert!(host.requests::<BlobSection>().is_empty());

    typed.send(SlotTyped {
        text: "harb".into(),
        ..SlotTyped::default()
    });
    cx.run_until_parked();
    let last = || {
        host.requests::<SetSlotFound>()
            .pop()
            .expect("what it found")
    };
    let found = last();
    let rows = (found.rows.iter()).map(|row| (row.title.as_str(), row.link.clone(), row.by_name));
    let rows: Vec<(&str, String, bool)> = rows.collect();
    let whole = [
        ("harbor", link("guild/rooms", "h"), true),
        ("The harbor", link("guild/notes", "7"), true),
        ("harbor lights", link("guild/notes", "9"), false),
    ];
    assert_eq!(rows, whole);
    let over = (found.text.as_str(), found.searching, found.missed);
    assert_eq!(over, ("harb", false, false));

    typed.send(SlotTyped::default());
    cx.run_until_parked();
    assert_eq!(last(), SlotFound::default());
    typed.send(SlotTyped {
        text: "room".into(),
        ..SlotTyped::default()
    });
    cx.run_until_parked();
    assert_eq!(
        host.requests::<BlobSection>().len(),
        3,
        "each program's once"
    );
}
