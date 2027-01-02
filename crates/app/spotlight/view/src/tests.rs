//! What a person sees for what they typed: the order, the headings and the words for nothing found;
//! and in Ask, whom they can ask and where their question stands.
use super::*;
use view::methods::{
    HostLog, HostMethods, Hosted, SpotlightAgents, SpotlightAskable, SpotlightAsked, SpotlightRow,
    SpotlightSection, SpotlightSource, refusal,
};
use view::testing::TestAppContext;
use view::wire::Node;

#[derive(Clone, Copy, Default)]
struct Ran {
    used: u32,
    last_used: Option<u32>,
}

fn row(row: u64, title: &str, ran: Ran) -> SpotlightRow {
    SpotlightRow {
        row,
        title: title.into(),
        used: ran.used,
        last_used: ran.last_used,
        ..SpotlightRow::default()
    }
}

fn app(number: u64, title: &str) -> SpotlightRow {
    SpotlightRow {
        app: true,
        ..row(number, title, Ran::default())
    }
}

fn under(title: &str, rows: Vec<SpotlightRow>) -> SpotlightSection {
    SpotlightSection {
        title: title.into(),
        rows,
    }
}

fn source(sections: Vec<SpotlightSection>) -> SpotlightSource {
    SpotlightSource {
        sections,
        ..SpotlightSource::default()
    }
}

/// The view, and what tells it what the app found for a text in the networks it knows, and that no
/// row of its own fits.
fn opened() -> (
    TestAppContext,
    impl Fn(&mut TestAppContext, &str, Vec<SpotlightSource>),
) {
    let mut cx = TestAppContext::new();
    let found = cx.host().stream::<WatchSpotlightFound>();
    let _asks = cx.host().stream::<WatchSpotlightAsk>();
    cx.open::<Spotlight>();
    cx.run_until_parked();
    assert!(lines(&cx).is_empty(), "nothing is said before the app says");
    let tell = move |cx: &mut TestAppContext, text: &str, networks: Vec<SpotlightSource>| {
        found.send(beside_the_apps_own(text, networks, Vec::new()));
        cx.run_until_parked();
    };
    (cx, tell)
}

fn beside_the_apps_own(
    text: &str,
    networks: Vec<SpotlightSource>,
    own: Vec<SpotlightRow>,
) -> SpotlightFound {
    let own = source(vec![under("", own)]);
    SpotlightFound {
        text: text.into(),
        sources: networks.into_iter().chain([own]).collect(),
    }
}

fn shown(text: &str, networks: Vec<SpotlightSource>) -> TestAppContext {
    let (mut cx, tell) = opened();
    tell(&mut cx, text, networks);
    cx
}

/// The rows shown for a text two networks hold much of, as each row is called, beside the app's own.
fn beside_much(text: &str, called: [&str; 2], own: Vec<SpotlightRow>) -> Vec<String> {
    let of = |first: u64, title: &str| {
        let rows = (first..first + 4).map(|nth| row(nth, title, Ran::default()));
        source(vec![under("", rows.collect())])
    };
    let networks = vec![of(1, called[0]), of(5, called[1])];
    let mut cx = TestAppContext::new();
    let found = cx.host().stream::<WatchSpotlightFound>();
    let _asks = cx.host().stream::<WatchSpotlightAsk>();
    cx.open::<Spotlight>();
    found.send(beside_the_apps_own(text, networks, own));
    cx.run_until_parked();
    lines(&cx)
}

fn page(number: u64, title: &str, caption: &str) -> SpotlightRow {
    SpotlightRow {
        meta: caption.into(),
        ..row(number, title, Ran::default())
    }
}

fn lines(cx: &TestAppContext) -> Vec<String> {
    fn walk(node: &Node, lines: &mut Vec<String>) {
        match node {
            Node::SpotlightRow { row, .. } => lines.push(row.to_string()),
            Node::Text(text) => lines.push(text.content.clone()),
            _ => {}
        }
        for child in node.children() {
            walk(child, lines);
        }
    }
    let mut lines = Vec::new();
    walk(cx.root(), &mut lines);
    lines
}

#[test]
fn nothing_typed_shows_what_they_ran_last_first_and_then_the_rest_as_listed() {
    let last = |last_used| Ran {
        used: 1,
        last_used: Some(last_used),
    };
    let dognet = source(vec![under(
        "",
        vec![row(1, "Chat", last(1)), app(2, "Pages"), app(3, "Tasks")],
    )]);
    let acme = source(vec![under("", vec![row(4, "Help", last(0))])]);
    let cx = shown("", vec![dognet, acme]);
    assert_eq!(lines(&cx), ["Recent", "4", "1", "All", "2", "3"]);
}

#[test]
fn whoever_ran_nothing_yet_sees_every_row_with_no_heading() {
    let cx = shown(
        "",
        vec![source(vec![under(
            "",
            vec![app(2, "Pages"), app(1, "Chat")],
        )])],
    );
    assert_eq!(lines(&cx), ["2", "1"]);
}

#[test]
fn ten_recent_rows_stand_apart_and_an_eleventh_goes_with_the_rest() {
    let ran = |nth: u32| Ran {
        used: 1,
        last_used: Some(nth),
    };
    let rows = (0..11)
        .map(|nth| row(u64::from(nth), "Row", ran(nth)))
        .collect();
    let cx = shown("", vec![source(vec![under("", rows)])]);
    let lines = lines(&cx);
    assert_eq!(lines[..2], ["Recent", "0"]);
    assert_eq!(lines[10..], ["9", "All", "10"]);
}

#[test]
fn what_is_typed_puts_an_app_of_the_network_in_front_first_then_fit_then_use() {
    let used = |used, last_used| Ran {
        used,
        last_used: Some(last_used),
    };
    let front = SpotlightSource {
        in_front: true,
        ..source(vec![under("", vec![app(1, "Space plans")])])
    };
    let other = source(vec![under(
        "",
        vec![
            app(2, "Plans"),
            row(3, "Plan of the week", used(1, 4)),
            row(4, "Plan of the month", used(1, 2)),
            row(5, "Plan of the year", used(6, 9)),
            row(6, "People and lanes", Ran::default()),
        ],
    )]);
    let cx = shown("plan", vec![other, front]);
    assert_eq!(lines(&cx), ["1", "5", "4", "3", "2", "6"]);
}

#[test]
fn much_the_networks_hold_buries_no_page_of_the_apps_own() {
    let own = || {
        vec![
            page(90, "Updates", "new versions of the app"),
            page(91, "Make recovery words", "acme"),
            page(92, "Appearance", "theme, dark mode, language, text size"),
        ]
    };
    let mut found = beside_much("updates", ["updates.rs", "Updates of June"], own());
    found.truncate(3);
    assert_eq!(found, ["1", "90", "2"]);
    let mut found = beside_much("recovery", ["Recovery drill", "recovery.md"], own());
    found.truncate(3);
    assert_eq!(found, ["1", "91", "2"]);
    let mut found = beside_much("language", ["Pick a language", "One language"], own());
    found.truncate(3);
    assert_eq!(found, ["1", "92", "2"]);
}

#[test]
fn a_network_leads_what_only_a_caption_of_the_apps_own_says() {
    let own = || vec![page(90, "Show only this window", "this desk")];
    assert_eq!(
        beside_much("desk", ["Desk plan", "My desk"], own())[..5],
        ["1", "2", "3", "4", "5"]
    );
    assert_eq!(
        beside_much("desk", ["Our desk", "My desk"], own())[..3],
        ["1", "90", "2"]
    );
}

#[test]
fn a_page_of_the_apps_own_they_ran_leads_as_any_row_they_ran() {
    let ran = Ran {
        used: 2,
        last_used: Some(0),
    };
    let own = vec![
        row(90, "Updates", ran),
        row(91, "Updates now", Ran::default()),
    ];
    let found = beside_much("updates", ["updates.rs", "Updates of June"], own);
    assert_eq!(found[..4], ["90", "1", "91", "2"]);
}

#[test]
fn an_app_fits_by_its_english_name_as_well_as_by_the_name_it_is_drawn_with() {
    let files = SpotlightRow {
        also: "Files".into(),
        ..app(1, "파일")
    };
    let rows = vec![app(2, "Old files"), files];
    for typed in ["files", "파일"] {
        let cx = shown(typed, vec![source(vec![under("", rows.clone())])]);
        assert_eq!(lines(&cx), ["1", "2"], "{typed}");
    }
}

#[test]
fn a_row_its_finder_gives_is_shown_though_its_name_does_not_fit() {
    let rows = vec![app(1, "Ledger"), app(2, "Rent")];
    let cx = shown("rent", vec![source(vec![under("", rows)])]);
    assert_eq!(lines(&cx), ["2", "1"]);
}

#[test]
fn what_is_found_under_a_heading_stands_together_across_networks_after_the_rest() {
    let of = |app_row, message, page| {
        source(vec![
            under("", vec![app(app_row, "Plan")]),
            under("Messages", vec![row(message, "hello", Ran::default())]),
            under("Pages", vec![row(page, "Trip", Ran::default())]),
        ])
    };
    let cx = shown("plan", vec![of(1, 2, 3), of(4, 5, 6)]);
    assert_eq!(
        lines(&cx),
        ["1", "4", "Messages", "2", "5", "Pages", "3", "6"]
    );
}

#[test]
fn a_text_nothing_fits_says_so_and_whether_all_was_searched() {
    let bare = |searching, missed| SpotlightSource {
        searching,
        missed,
        ..source(vec![under("Messages", Vec::new())])
    };
    let cx = shown("zz", vec![bare(false, false)]);
    assert_eq!(lines(&cx), ["Nothing matches \u{201c}zz\u{201d}"]);
    let cx = shown("zz", vec![bare(false, true), bare(true, false)]);
    assert!(cx.is_reading("Searching"));
    assert!(lines(&cx).is_empty(), "{:?}", lines(&cx));
    let cx = shown("zz", vec![bare(false, true)]);
    assert_eq!(
        lines(&cx),
        [
            "Nothing matches \u{201c}zz\u{201d}",
            "Some of it could not be searched."
        ]
    );
}

#[test]
fn that_nothing_matched_stands_with_its_text_until_the_next_one_is_answered() {
    let messages = |rows, earlier| SpotlightSource {
        earlier,
        missed: true,
        ..source(vec![under("Messages", rows)])
    };
    let nothing = |text: &str| {
        [
            format!("Nothing matches \u{201c}{text}\u{201d}"),
            "Some of it could not be searched.".to_owned(),
        ]
    };
    let (mut cx, tell) = opened();
    tell(&mut cx, "launchx", vec![messages(Vec::new(), false)]);
    assert_eq!(lines(&cx), nothing("launchx"));
    tell(&mut cx, "launch", vec![messages(Vec::new(), true)]);
    assert_eq!(lines(&cx), nothing("launchx"), "\"launch\" is not answered");
    let found = vec![row(1, "Launch", Ran::default())];
    tell(&mut cx, "launch", vec![messages(found, false)]);
    assert_eq!(lines(&cx), ["Messages", "1"]);
    tell(&mut cx, "launchy", vec![messages(Vec::new(), true)]);
    assert!(cx.is_reading("Searching"));
    assert!(lines(&cx).is_empty(), "{:?}", lines(&cx));
    tell(&mut cx, "launchy", vec![messages(Vec::new(), false)]);
    assert_eq!(lines(&cx), nothing("launchy"));
}

#[test]
fn a_korean_reader_reads_its_words_in_korean() {
    let ran = Ran {
        used: 1,
        last_used: Some(0),
    };
    let rows = vec![row(1, "Chat", ran), app(2, "Pages")];
    let mut cx = shown("", vec![source(vec![under("", rows)])]);
    cx.simulate_locale(&["ko-KR"]);
    cx.run_until_parked();
    assert_eq!(lines(&cx), ["최근", "1", "전체", "2"]);
}

fn askable(network: &str, agents: SpotlightAgents) -> SpotlightAskable {
    SpotlightAskable {
        network: network.into(),
        agents,
    }
}

fn agents(rows: &[u64]) -> SpotlightAgents {
    let agent = |number: &u64| row(*number, "agent", Ran::default());
    SpotlightAgents::These(rows.iter().map(agent).collect())
}

fn choosing(networks: Vec<SpotlightAskable>) -> SpotlightAsk {
    SpotlightAsk {
        networks,
        choosing: true,
        ..SpotlightAsk::default()
    }
}

fn asked(ask: SpotlightAsk) -> TestAppContext {
    let mut cx = TestAppContext::new();
    let _found = cx.host().stream::<WatchSpotlightFound>();
    let asks = cx.host().stream::<WatchSpotlightAsk>();
    cx.open::<Spotlight>();
    cx.run_until_parked();
    asks.send(Some(ask));
    cx.run_until_parked();
    cx
}

#[test]
fn agents_stand_under_their_network_while_the_person_picks_one_and_what_was_found_comes_back() {
    let mut cx = TestAppContext::new();
    let found = cx.host().stream::<WatchSpotlightFound>();
    let asks = cx.host().stream::<WatchSpotlightAsk>();
    cx.open::<Spotlight>();
    cx.run_until_parked();
    found.send(beside_the_apps_own(
        "rent",
        Vec::new(),
        vec![app(1, "Rent")],
    ));
    asks.send(None);
    cx.run_until_parked();
    assert_eq!(lines(&cx), ["1"]);
    let ask = choosing(vec![
        askable("dognet", agents(&[21, 17])),
        askable("empty", agents(&[])),
        askable("away", SpotlightAgents::Reading),
        askable("acme", agents(&[5])),
    ]);
    let unpicked = SpotlightAsk {
        choosing: false,
        ..ask.clone()
    };
    asks.send(Some(unpicked));
    cx.run_until_parked();
    assert!(lines(&cx).is_empty(), "{:?}", lines(&cx));
    asks.send(Some(ask));
    cx.run_until_parked();
    assert_eq!(lines(&cx), ["dognet", "21", "17", "acme", "5"]);
    asks.send(None);
    cx.run_until_parked();
    assert_eq!(lines(&cx), ["1"]);
}

#[test]
fn where_the_question_stands_is_said_with_and_without_the_agents() {
    let ask = |stands, choosing| SpotlightAsk {
        networks: vec![askable("dognet", agents(&[21]))],
        to: Some(21),
        choosing,
        stands,
    };
    let sending = asked(ask(SpotlightAsked::Sending, false));
    assert_eq!(lines(&sending), ["Sending\u{2026}"]);
    let refused = SpotlightAsked::Refused("not an agent".into());
    let refused = asked(ask(refused, true));
    assert_eq!(lines(&refused), ["Not sent: not an agent", "dognet", "21"]);
    let in_doubt = asked(ask(SpotlightAsked::InDoubt, false));
    let said = lines(&in_doubt).concat();
    assert!(said.starts_with("No answer came back."), "{said}");
}

#[test]
fn with_no_agent_to_pick_it_says_why() {
    let unread = || askable("away", SpotlightAgents::Unread("the node is away".into()));
    let none = asked(choosing(vec![askable("dognet", agents(&[]))]));
    assert_eq!(lines(&none), ["No agent answers you yet."]);
    let away = asked(choosing(vec![askable("dognet", agents(&[])), unread()]));
    assert_eq!(
        lines(&away),
        ["The agents that answer you could not be read: the node is away"]
    );
    let reading = askable("dognet", SpotlightAgents::Reading);
    let reading = asked(choosing(vec![unread(), reading]));
    assert!(reading.is_reading("Reading the agents that answer you"));
    assert!(lines(&reading).is_empty(), "{:?}", lines(&reading));
}

#[test]
fn an_app_from_before_ask_is_not_asked_for_it_and_no_one_is_told_that_it_is_old() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<HostMethods>(|()| {
        let kinds = view::methods::ALL.iter().copied();
        let kinds = kinds.filter(|kind| *kind != WatchSpotlightAsk::KIND);
        Ok(Hosted {
            level: WatchSpotlightAsk::SINCE - 1,
            kinds: kinds.map(str::to_owned).collect(),
        })
    });
    (cx.host()).refuse::<WatchSpotlightAsk>(refusal::UNKNOWN_REQUEST, "no such method");
    let found = cx.host().stream::<WatchSpotlightFound>();
    cx.open::<Spotlight>();
    cx.run_until_parked();
    found.send(beside_the_apps_own(
        "rent",
        Vec::new(),
        vec![app(1, "Rent")],
    ));
    cx.run_until_parked();
    assert_eq!(lines(&cx), ["1"]);
    assert!(cx.host().requests::<WatchSpotlightAsk>().is_empty());
    assert!(cx.host().requests::<HostLog>().is_empty());
}
