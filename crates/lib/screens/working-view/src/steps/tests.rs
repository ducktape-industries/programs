use super::*;
use crate::story::{Stories, began};
use abi::open::Open;
use agents_trait::{CallPart, Gist, Told, ToolKind};
use view::wire::Node;

const SAID: [&str; 5] = ["reading code", "a", "b", "c", "searching code"];

fn steps(said: &[&str], back: usize) -> Vec<Step> {
    let part = |nth: usize| CallPart {
        call: nth.to_string(),
        nth: 0,
    };
    let calls = said.iter().enumerate().map(|(nth, doing)| Told::Called {
        part: part(nth),
        doing: (*doing).into(),
        kind: None,
    });
    let answers = (0..back).map(|nth| Told::CameBack {
        call: nth.to_string(),
        links: Vec::new(),
    });
    let told = calls.chain(answers);
    let gist = Gist {
        seq: 1,
        time: 0,
        told: told.map(|told| Open::of(&told)).collect(),
    };
    let told = Stories::of(&[gist]).led(None, 0, None);
    told.expect("to now").steps
}

fn texts(node: &Node) -> Vec<String> {
    let own = match node {
        Node::Text(text) => vec![text.content.clone()],
        _ => Vec::new(),
    };
    let below = node.children().iter().flat_map(texts);
    own.into_iter().chain(below).collect()
}

fn drawn(element: impl IntoElement) -> Vec<String> {
    texts(&view::testing::lower(|_: &mut Context<()>| element).0)
}

fn running(words: &str) -> Doing {
    Doing::Tool {
        words: words.into(),
        nth: 9,
        kind: Some(ToolKind::Looks),
        icon: None,
    }
}

#[test]
fn an_agent_at_work_shows_its_last_steps_and_what_it_does_now() {
    let (theme, ladder) = (Theme::light(), &design::TOUCH);
    let steps = steps(&SAID, 4);
    let now = running("searching code");
    let at_work = under_way(&steps, &now, None, false, &theme, ladder);
    assert_eq!(drawn(at_work), ["A", "B", "C", "Searching code"]);
    let thinking = under_way(&[], &Doing::Thinking, None, false, &theme, ladder);
    assert_eq!(drawn(thinking), ["Thinking"]);
}

#[test]
fn a_finished_story_folds_into_one_line_and_opens_to_each_kind_of_step_once() {
    let (theme, ladder) = (Theme::light(), &design::TOUCH);
    let line = folded("line", "3 steps".into(), false, &theme, ladder);
    assert_eq!(drawn(line), ["3 steps"]);
    let steps = steps(&["reading code", "searching code", "reading code"], 3);
    let rows = drawn(all(&steps, &theme, ladder));
    assert_eq!(rows, ["Reading code, 2 times", "Searching code"]);
}

#[test]
fn how_long_a_step_runs_is_said_from_its_first_minute_on() {
    let now = 30 * MINUTE;
    assert_eq!(once_long(now, now - MINUTE + 1), "");
    assert_eq!(once_long(now, now - 24 * MINUTE), "24 minutes");
    assert_eq!(elapsed(now, now - 12_000), "12s");
    assert_eq!(elapsed(now, now - 24 * MINUTE), "24 minutes");
}

#[test]
fn a_step_that_runs_began_at_its_own_call_whatever_was_called_or_heard_since() {
    let gist = |seq: u64, told: &[Told]| Gist {
        seq,
        time: seq * MINUTE,
        told: told.iter().map(Open::of).collect(),
    };
    let calls = |call: &str, doing: &str| Told::Called {
        part: CallPart {
            call: call.into(),
            nth: 0,
        },
        doing: doing.into(),
        kind: None,
    };
    let back = |call: &str| Told::CameBack {
        call: call.into(),
        links: Vec::new(),
    };
    let mut stories = Stories::of(&[
        gist(1, &[calls("a", "running a build")]),
        gist(2, &[back("a"), calls("b", "running a build")]),
        gist(3, &[calls("c", "reading code")]),
        gist(4, &[]),
    ]);
    let steps = |stories: &Stories| stories.led(None, 0, None).unwrap().steps;
    let since = |stories: &Stories, doing: &str| began(&steps(stories), &running(doing));
    assert_eq!(since(&stories, "running a build"), Some(2 * MINUTE));
    assert_eq!(since(&stories, "reading code"), Some(3 * MINUTE));
    assert_eq!(
        since(&stories, "running a test"),
        None,
        "called before what was read"
    );
    assert_eq!(began(&steps(&stories), &Doing::Thinking), None);
    stories.fold(&[gist(5, &[back("b")])]);
    assert_eq!(since(&stories, "running a build"), None);
}

#[test]
fn how_long_an_ask_took_is_said_in_minutes_and_then_in_hours() {
    let minutes = [0, 1, 3, 59, 61, 100];
    let said = minutes.map(|minutes| lasted(minutes * MINUTE));
    assert_eq!(
        said,
        [
            "1 minute",
            "1 minute",
            "3 minutes",
            "59 minutes",
            "1 hour",
            "2 hours"
        ]
    );
}
