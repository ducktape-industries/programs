use view::design::{POINTER, TOUCH};
use view::testing::lower;
use view::wire::Node;

use super::*;

const NOON: u64 = 1_790_000_000_000;
const AN_HOUR: u64 = 3_600_000;

fn limit(called: &str, used: u64, resets: Option<u64>) -> Limit {
    Limit {
        id: called.into(),
        called: called.into(),
        used,
        resets,
    }
}

fn read(since: Since) -> Option<(u64, Since)> {
    Some((NOON - AN_HOUR, since))
}

fn words(said: &Said, drawn: Drawn, ladder: &Ladder) -> Vec<String> {
    let (said, ladder) = (said.clone(), *ladder);
    let theme = Theme::light();
    let (node, _, _) =
        lower(move |_: &mut Context<()>| meters(&said, "limit", drawn, &ladder, &theme));
    let mut words = Vec::new();
    gather(&node, &mut words);
    words
}

fn gather(node: &Node, words: &mut Vec<String>) {
    match node.text() {
        Some(text) => words.push(text.to_owned()),
        None => node
            .children()
            .iter()
            .for_each(|child| gather(child, words)),
    }
}

#[test]
fn a_limit_says_how_much_is_used_and_when_it_is_full_again() {
    let limits = [
        limit("5 hours", 370_000, Some(NOON + AN_HOUR)),
        limit("7 days", 1_200_000, None),
        limit("30 days", 0, None),
    ];
    let said = Said::of(&limits, None, NOON);
    let of = |at: usize| (said.bars[at].reading.as_str(), said.bars[at].share);
    assert_eq!(of(0), ("37% used", 0.37));
    assert_eq!(of(1), ("120% used", 1.));
    assert_eq!(of(2), ("0% used", 0.));
    let notes = said.bars.iter().map(|bar| bar.note.clone());
    let at = design::moment(NOON + AN_HOUR, NOON);
    let told = [
        Some(format!("Resets {at}")),
        Some("Reset time not told".into()),
        None,
    ];
    assert!(notes.eq(told), "nothing is used of the last: {said:?}");
    assert_eq!((said.past.len(), said.read_at), (0, None));
}

#[test]
fn one_that_is_full_again_since_it_was_read_is_a_line_and_no_bar() {
    let limits = [
        limit("5 hours", 340_000, Some(NOON)),
        limit("7 days", 120_000, Some(NOON + 9 * AN_HOUR)),
    ];
    let before = Said::of(&limits, read(Since::Nothing), NOON - 1);
    assert_eq!((before.bars.len(), before.past.len()), (2, 0));
    let said = Said::of(&limits, read(Since::Nothing), NOON);
    let left: Vec<&str> = said.bars.iter().map(|bar| bar.label.as_str()).collect();
    assert_eq!(left, ["7 days"]);
    let at = design::moment(NOON, NOON);
    let was = format!("5 hours: 34% used, reset {at}, not read since");
    assert_eq!(said.past, [was]);
    let all_past = Said::of(&limits[..1], None, NOON);
    assert!(!all_past.is_empty(), "it still says what was read");
    assert!(Said::of(&[], None, NOON).is_empty());
}

#[test]
fn it_says_when_it_was_read_and_whether_more_was_used_since() {
    let at = design::moment(NOON - AN_HOUR, NOON);
    let said = |since: Since| Said::of(&[], read(since), NOON).read_at;
    assert_eq!(said(Since::Nothing), Some(format!("As of {at}")));
    let used = format!("As of {at} · used since");
    assert_eq!(said(Since::Used), Some(used));
    let perhaps = format!("As of {at} · may have been used since");
    assert_eq!(said(Since::PerhapsUsed), Some(perhaps));
}

#[test]
fn a_length_is_told_in_the_largest_unit_that_is_whole() {
    let lengths = [300, 1_440, 10_080, 60, 90, 1].map(lasting);
    let told = [
        "5 hours",
        "1 day",
        "7 days",
        "1 hour",
        "90 minutes",
        "1 minute",
    ];
    assert_eq!(lengths, told);
    assert_eq!([1, 3].map(lasting_months), ["1 month", "3 months"]);
    let of_a_part = of_a_part(lasting(300), "Gemini Models".into());
    assert_eq!(of_a_part, "5 hours, Gemini Models");
}

#[test]
fn a_time_names_its_year_only_where_its_day_alone_could_be_another_years() {
    const A_DAY: u64 = 24 * AN_HOUR;
    let soon = moment(NOON + 3 * A_DAY, NOON);
    let day = design::day_and_month(NOON + 3 * A_DAY);
    assert!(soon.starts_with(&day) && !soon.contains("2026"), "{soon}");
    let late = moment(NOON + 330 * A_DAY, NOON);
    assert_eq!(late, design::moment(NOON + 330 * A_DAY, NOON));
}

#[test]
fn every_layout_says_the_same_and_when_it_was_read_once() {
    let limits = [
        limit("5 hours", 340_000, Some(NOON)),
        limit("7 days", 120_000, Some(NOON + AN_HOUR)),
        limit("30 days", 0, None),
    ];
    let said = Said::of(&limits, read(Since::Used), NOON);
    let line = said.past[0].as_str();
    let as_of = said.read_at.as_deref().expect("when it was read");
    let a_line_each = Drawn {
        a_line_each: true,
        ..Drawn::default()
    };
    let layouts = [
        (Drawn::default(), POINTER),
        (Drawn::default(), TOUCH),
        (a_line_each, TOUCH),
    ];
    for (drawn, ladder) in layouts {
        let words = words(&said, drawn, &ladder);
        for once in ["7 days", "12% used", "30 days", "0% used", line, as_of] {
            let times = words.iter().filter(|word| *word == once).count();
            assert_eq!(times, 1, "{once} in {drawn:?}: {words:?}");
        }
    }
}
