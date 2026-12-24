use super::*;
use crate::story::Stories;
use abi::open::Open;
use harness_contract::{Asked, Gist, GistPart, GistTold, Principal, ToolKind};
use view::wire::Node;

const SAID: [&str; 5] = ["reading code", "a", "b", "c", "searching code"];

fn steps(said: &[&str], back: usize) -> Vec<Step> {
    let part = |nth: usize| GistPart {
        call: nth.to_string(),
        nth: 0,
    };
    let asked = GistTold::Asked(Asked {
        by: Principal::Root,
        name: None,
        at: None,
        text: "go".into(),
        answered_at: Vec::new(),
    });
    let calls = said
        .iter()
        .enumerate()
        .map(|(nth, doing)| GistTold::Called {
            part: part(nth),
            doing: (*doing).into(),
            kind: None,
        });
    let answers = (0..back).map(|nth| GistTold::CameBack {
        call: nth.to_string(),
        links: Vec::new(),
    });
    let told = [asked].into_iter().chain(calls).chain(answers);
    let gist = Gist {
        seq: 1,
        time: 0,
        told: told.map(|told| Open::of(&told)).collect(),
    };
    Stories::of(&[gist]).all.remove(0).steps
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
    let folded = under_way(&steps, &now, false, false, &theme, ladder);
    assert_eq!(drawn(folded), ["A", "B", "C", "Searching code"]);
    let open = under_way(&steps, &now, false, true, &theme, ladder);
    let every = ["Reading code", "A", "B", "C", "Searching code"];
    assert_eq!(drawn(open), every);
    let thinking = under_way(&[], &Doing::Thinking, false, false, &theme, ladder);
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
