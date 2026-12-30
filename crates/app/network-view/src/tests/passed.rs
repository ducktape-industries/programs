//! A vote that passed, as its link opens it: when, who asked, and what of it was left out and why.
use programs::{Asked, Change, Entry, Step, Unlanded, Why};
use valset::{Motion, Outcome, Part, Passed, WebUpdate};
use view::testing::TestAppContext;

use super::host::*;

const KEVIN: u64 = 2;
const WHEN: &str = "It was approved on 1 Jan 1970 at 3:40 PM.";
const LEFT_OUT: &str = "What was left out";
const WAS_FOR: &str = "What it was for";
const CHAT: &str = "ducktape-industries/chat";
const FILES: &str = "ducktape-industries/files";
/// The block the last program answered the vote in, some after the one it passed in.
const ANSWERED: u64 = HEIGHT + 2;

fn sets(program: &str) -> Change {
    Change::Set(Entry {
        program: program.into(),
        code: blob(9),
        params: Vec::new(),
    })
}

/// A web app and new code for chat and files, in one vote.
fn all() -> Motion {
    let step = |program| Step {
        change: sets(program),
        expected: Some(blob(1)),
        after: Vec::new(),
    };
    let together = programs::Op::ScheduleTogether {
        blocks: 60,
        changes: [CHAT, FILES].map(step).into(),
    };
    Motion::Together(vec![
        Part::Web(WebUpdate {
            previous: None,
            archive: blob(8),
        }),
        part(abi::role::PROGRAMS, abi::encode(&together)),
    ])
}

fn refused(why: &str) -> Outcome {
    Outcome::Refused {
        code: abi::reason::INVALID_INPUT.into(),
        why: why.into(),
    }
}

/// A change of chat that programs had from the first block to the last, and that never landed.
fn never_landed([asked, ended]: [u64; 2], why: Why) -> Unlanded {
    let at = |height| Asked { height, time: 0 };
    Unlanded {
        height: ended,
        ended: at(ended),
        program: CHAT.into(),
        change: sets(CHAT),
        stays: Some(blob(1)),
        by: None,
        asked: Some(at(asked)),
        source: None,
        why,
    }
}

fn opened(
    outcome: Outcome,
    unlanded: impl Into<Option<Vec<Unlanded>>>,
    touch: bool,
) -> TestAppContext {
    opened_without(&[], outcome, unlanded, touch)
}

/// `left_out` are the programs valset was answered are left as they were.
fn opened_without(
    left_out: &[&str],
    outcome: Outcome,
    unlanded: impl Into<Option<Vec<Unlanded>>>,
    touch: bool,
) -> TestAppContext {
    let motion = all();
    open(Net {
        passed: vec![Passed {
            asked_by: Some(KEVIN),
            answered: ANSWERED,
            left_out: left_out.iter().map(|name| (*name).to_owned()).collect(),
            ..passed(&motion, outcome)
        }],
        unlanded: unlanded.into(),
        touch,
        route: Some(format!("vote/{}", id(&motion))),
        ..Net::default()
    })
}

/// The web app's part refused, and one of the two programs' changes never landed.
pub fn in_part(touch: bool) -> TestAppContext {
    let changed = refused("the web app changed after this was asked");
    let outcome = Outcome::Each(vec![changed, Outcome::Applied]);
    let chat = never_landed([HEIGHT, HEIGHT + 60], does_not_load());
    opened(outcome, vec![chat], touch)
}

#[test]
fn a_part_its_program_refused_is_named_with_the_reason() {
    let why = "programs: Op did not decode";
    for touch in [false, true] {
        let outcome = Outcome::Each(vec![Outcome::Applied, refused(why)]);
        let cx = opened(outcome, Vec::new(), touch);
        reads(&cx, &["Approved in part", WHEN, "Asked by", "Kevin"]);
        let left_out = under(&cx, LEFT_OUT);
        let expected = ["Update chat and files", "Programs: Op did not decode"];
        assert_eq!(left_out[..2], expected);
        reads(&cx, &[WAS_FOR, "New version of the web app"]);
    }
}

fn applied() -> Outcome {
    Outcome::Each(vec![Outcome::Applied, Outcome::Applied])
}

fn does_not_load() -> Why {
    Why::Refused(abi::Refusal::new("trap", "its code does not load"))
}

#[test]
fn a_change_programs_had_as_it_answered_the_vote_and_never_landed_is_named_with_the_reason() {
    let rows = [
        // scheduled by the vote, in the block it passed in and in a later one
        [HEIGHT, HEIGHT + 60],
        [ANSWERED, ANSWERED + 60],
        // waited already
        [HEIGHT - 9, HEIGHT + 51],
    ];
    for row in rows {
        let cx = opened(applied(), vec![never_landed(row, does_not_load())], false);
        reads(&cx, &["Approved in part", WHEN]);
        let expected = ["New version of chat", "Its code does not load", WAS_FOR];
        assert_eq!(under(&cx, LEFT_OUT)[..3], expected, "{row:?}");
    }
}

#[test]
fn a_change_of_another_time_or_to_other_code_is_not_the_votes() {
    let after = never_landed([ANSWERED + 1, ANSWERED + 61], does_not_load());
    let before = never_landed([HEIGHT - 9, HEIGHT - 1], does_not_load());
    let another = Unlanded {
        change: Change::Remove(CHAT.into()),
        ..never_landed([HEIGHT, HEIGHT + 60], does_not_load())
    };
    let cx = opened(applied(), vec![after, another, before], false);
    reads(&cx, &["Approved", WHEN]);
    assert!(!cx.has_text(LEFT_OUT), "{:?}", cx.texts());
}

#[test]
fn a_program_the_vote_left_out_is_named_whether_or_not_programs_says_why() {
    for touch in [false, true] {
        let row = never_landed([ANSWERED, ANSWERED], does_not_load());
        for (unlanded, why) in [
            (Some(vec![row]), "Its code does not load"),
            (Some(Vec::new()), "No reason was given"),
            (None, "No reason was given"),
        ] {
            let cx = opened_without(&[CHAT], applied(), unlanded, touch);
            reads(&cx, &["Approved in part"]);
            let expected = ["New version of chat", why, WAS_FOR];
            assert_eq!(under(&cx, LEFT_OUT)[..3], expected);
        }
    }
}

#[test]
fn a_vote_of_which_nothing_was_done_says_so_however_its_parts_came_to_nothing() {
    let web_refused = || Outcome::Each(vec![refused("the web app changed"), Outcome::Applied]);
    let files = Unlanded {
        program: FILES.into(),
        change: sets(FILES),
        ..never_landed([ANSWERED, ANSWERED + 60], does_not_load())
    };
    let both_refused = Outcome::Each(vec![refused("the web app changed"), refused("no")]);
    for cx in [
        opened(both_refused, Vec::new(), false),
        opened_without(&[CHAT, FILES], web_refused(), None, false),
        opened_without(&[CHAT], web_refused(), vec![files], false),
    ] {
        reads(&cx, &["Nothing done", LEFT_OUT, "The web app changed"]);
        assert!(!cx.has_text("Approved in part"), "{:?}", cx.texts());
    }
}

#[test]
fn a_vote_still_carried_out_says_so() {
    let outcome = Outcome::Each(vec![Outcome::Applied, Outcome::Sent]);
    let cx = opened(outcome, Vec::new(), false);
    reads(&cx, &["Under way"]);
    assert!(!cx.has_text(LEFT_OUT), "{:?}", cx.texts());
}
