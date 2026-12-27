//! Where a line's words fall at a phone's widths, in each language, laid out as the app lays it.
use store::standings::Tone;
use view::testing::laid::{LETTER, laid as laid_out};
use view::{Tongue, says};

use super::*;

const PHONE: f32 = 370.;
const LONG: &str =
    "payments #12 · Refunds open as a screen of their own, with who asked for each and when";

/// One text of a drawn line: the box it is cut to, and how wide it is whole.
#[derive(Debug)]
struct Cell {
    says: String,
    left: f32,
    right: f32,
    whole: f32,
}

impl Cell {
    fn is_whole(&self) -> bool {
        self.right - self.left >= self.whole
    }
}

fn laid(line: &Line, title: Option<&str>, width: f32) -> Vec<Cell> {
    let (node, styles, _) = view::testing::lower(|cx: &mut Context<()>| {
        cx.time_is(780_000);
        super::line("line", line, title, &Theme::light(), &design::TOUCH)
    });
    let said = laid_out(&node, &styles, width).said().into_iter();
    let cell = |said: view::testing::laid::Said| Cell {
        says: said.says,
        left: said.within.left,
        right: said.within.right,
        whole: said.whole,
    };
    said.map(cell).collect()
}

fn in_each_language(reads: impl Fn()) {
    for tongue in [Tongue::English, Tongue::Korean] {
        tongue.saying(&reads);
    }
}

fn line_of(stands: Stands) -> Line {
    let stood = Stood { stands, since: 0 };
    let mut names = Names {
        account: &mut |_| "tech".into(),
        place: &|_| Some("#engineering".into()),
        waits: &Waits::default(),
    };
    Line::of(&stood, &mut names, |_| Wearer::unknown(), Some(0))
}

fn held(hold: Hold) -> Line {
    line_of(Stands::Held(hold))
}

fn assert_none_overlap(cells: &[Cell]) {
    for pair in cells.windows(2) {
        assert!(pair[0].right <= pair[1].left, "drawn over: {cells:#?}");
    }
}

#[test]
fn whom_a_thing_waits_on_is_whole_beside_a_title_cut_short() {
    in_each_language(|| {
        let cells = laid(&held(Hold::Account(21)), Some(LONG), PHONE);
        assert_none_overlap(&cells);
        let [state, whom, title, ago] = &cells[..] else {
            panic!("{cells:#?}");
        };
        let said = [&state.says, &whom.says, &title.says, &ago.says];
        let waits = says!("Waiting on", "기다리는 중:");
        assert_eq!(said, [waits, "tech", LONG, &design::ago(780_000, 0)]);
        assert!(
            state.is_whole() && whom.is_whole() && ago.is_whole(),
            "{cells:#?}"
        );
        assert!(!title.is_whole(), "{cells:#?}");
    });
}

#[test]
fn what_an_agent_does_and_a_programs_word_are_whole_beside_a_title_cut_short() {
    let working = Stands::Working {
        agent: 21,
        conversation: 41,
        doing: Doing::Tool {
            words: "reading code".into(),
            nth: 1,
            kind: None,
            icon: None,
        },
    };
    let merged = Stands::Said {
        word: "Merged".into(),
        tone: Tone::Good,
    };
    for line in [working, merged].map(line_of) {
        let cells = laid(&line, Some(LONG), PHONE);
        assert_none_overlap(&cells);
        let said = cells.iter().find(|cell| cell.says == line.words());
        assert!(said.expect("its words").is_whole(), "{cells:#?}");
    }
}

#[test]
fn a_long_hold_and_a_long_title_share_what_the_state_word_leaves() {
    in_each_language(|| {
        let waits_on_a_change = held(Hold::Words(LONG.into()));
        let cells = laid(&waits_on_a_change, Some(LONG), PHONE);
        assert_none_overlap(&cells);
        let [state, hold, title, _] = &cells[..] else {
            panic!("{cells:#?}");
        };
        assert!(state.is_whole(), "{cells:#?}");
        let (hold, title) = (hold.right - hold.left, title.right - title.left);
        assert!(title >= hold, "the title keeps half: {cells:#?}");
        assert!(title - hold <= 2. * LETTER, "and no more: {cells:#?}");
    });
}

#[test]
fn a_short_title_leaves_a_long_hold_the_room_it_does_not_need() {
    in_each_language(|| {
        let cells = laid(&held(Hold::Words(LONG.into())), Some("Refunds"), PHONE);
        assert_none_overlap(&cells);
        let [state, hold, title, ago] = &cells[..] else {
            panic!("{cells:#?}");
        };
        assert!(state.is_whole() && title.is_whole(), "{cells:#?}");
        assert!(!hold.is_whole(), "{cells:#?}");
        let blank = ago.left - (title.left + title.whole);
        assert!(blank < 2. * LETTER, "{cells:#?}");
    });
}

#[test]
fn a_line_with_no_title_takes_its_whole_width_with_its_time_at_the_end() {
    in_each_language(|| {
        for hold in [Hold::Account(21), Hold::Words(LONG.into())] {
            let cells = laid(&held(hold), None, PHONE);
            assert_none_overlap(&cells);
            assert!(cells[0].is_whole(), "{cells:#?}");
            let ago = cells.last().expect("how long ago");
            assert!((PHONE - ago.right).abs() < 1., "{cells:#?}");
        }
    });
}

#[test]
fn a_line_is_read_whole_in_a_pane_narrower_than_a_phone() {
    let line = held(Hold::Account(21));
    let cut = |ladder: &design::Ladder| {
        let (node, styles, _) = view::testing::lower(|_: &mut Context<()>| {
            super::line("line", &line, Some(LONG), &Theme::light(), ladder)
        });
        view::testing::cut(&node, &styles)
    };
    assert_eq!(cut(&design::TOUCH), ["Waiting on", "tech", LONG]);
    let narrow = design::Ladder {
        narrow: true,
        ..design::TOUCH
    };
    assert_eq!(cut(&narrow), [""; 0]);
}

#[test]
fn no_word_of_a_line_is_drawn_over_another_at_any_phones_width() {
    in_each_language(|| {
        let message = Hold::Message {
            channel: "eng".into(),
            from: Some(18),
        };
        let lines = [
            held(Hold::Account(21)),
            held(Hold::Words(LONG.into())),
            held(message),
            line_of(Stands::Stopped),
        ];
        for width in (280..=430).step_by(10) {
            for line in &lines {
                assert_none_overlap(&laid(line, Some(LONG), width as f32));
            }
        }
    });
}
