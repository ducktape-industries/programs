//! What a person sees for what they typed: the order, the headings and the words for nothing found.
use super::*;
use view::methods::{SpotlightRow, SpotlightSection, SpotlightSource};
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

/// The view, and what tells it what the app found for a text.
fn opened() -> (
    TestAppContext,
    impl Fn(&mut TestAppContext, &str, Vec<SpotlightSource>),
) {
    let mut cx = TestAppContext::new();
    let found = cx.host().stream::<WatchSpotlightFound>();
    cx.open::<Spotlight>();
    cx.run_until_parked();
    assert!(lines(&cx).is_empty(), "nothing is said before the app says");
    let tell = move |cx: &mut TestAppContext, text: &str, sources| {
        found.send(SpotlightFound {
            text: text.into(),
            sources,
        });
        cx.run_until_parked();
    };
    (cx, tell)
}

fn shown(text: &str, sources: Vec<SpotlightSource>) -> TestAppContext {
    let (mut cx, tell) = opened();
    tell(&mut cx, text, sources);
    cx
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
    let own = source(vec![under("", vec![row(4, "Help", last(0))])]);
    let cx = shown("", vec![dognet, own]);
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
    assert!(cx.is_reading("Searching messages and pages"));
    assert!(lines(&cx).is_empty(), "{:?}", lines(&cx));
    let cx = shown("zz", vec![bare(false, true)]);
    assert_eq!(
        lines(&cx),
        [
            "Nothing matches \u{201c}zz\u{201d}",
            "Some messages or pages could not be searched."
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
            "Some messages or pages could not be searched.".to_owned(),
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
    assert!(cx.is_reading("Searching messages and pages"));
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
