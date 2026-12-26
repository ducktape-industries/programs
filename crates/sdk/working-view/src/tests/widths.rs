//! Where a line's words fall at a phone's widths, laid out by the engine gpui lays views out with,
//! every letter of a word as wide as the next.
use store::standings::Tone;
use taffy::{
    AvailableSpace, Dimension, LengthPercentage, LengthPercentageAuto, NodeId, Size, Style,
    TaffyTree,
};
use view::wire::{Node, Styles};

use super::*;

const LETTER: f32 = 6.;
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

struct Sheet<'a> {
    styles: &'a Styles,
    boxes: TaffyTree<f32>,
    said: Vec<(NodeId, String)>,
}

fn px(length: gpui::AbsoluteLength) -> f32 {
    f32::from(length.to_pixels(gpui::px(design::ROOT as f32)))
}

fn dimension(length: Option<gpui::Length>) -> Dimension {
    use gpui::DefiniteLength::{Absolute, Fraction};
    match length {
        Some(gpui::Length::Definite(Absolute(length))) => Dimension::length(px(length)),
        Some(gpui::Length::Definite(Fraction(part))) => Dimension::percent(part),
        Some(gpui::Length::Auto) | None => Dimension::auto(),
    }
}

fn least(length: Option<gpui::Length>) -> LengthPercentageAuto {
    use gpui::DefiniteLength::{Absolute, Fraction};
    match length {
        Some(gpui::Length::Definite(Absolute(length))) => LengthPercentageAuto::length(px(length)),
        Some(gpui::Length::Definite(Fraction(part))) => LengthPercentageAuto::percent(part),
        Some(gpui::Length::Auto) | None => LengthPercentageAuto::auto(),
    }
}

fn gap(length: Option<gpui::DefiniteLength>) -> LengthPercentage {
    match length {
        Some(gpui::DefiniteLength::Absolute(length)) => LengthPercentage::length(px(length)),
        Some(gpui::DefiniteLength::Fraction(part)) => LengthPercentage::percent(part),
        None => LengthPercentage::length(0.),
    }
}

fn boxed(style: &gpui::StyleRefinement) -> Style {
    let overflow = |along: Option<gpui::Overflow>| match along {
        Some(gpui::Overflow::Hidden) => taffy::Overflow::Hidden,
        _ => taffy::Overflow::Visible,
    };
    Style {
        display: match style.display {
            Some(gpui::Display::Flex) => taffy::Display::Flex,
            _ => taffy::Display::Block,
        },
        overflow: taffy::Point {
            x: overflow(style.overflow.x),
            y: overflow(style.overflow.y),
        },
        size: Size {
            width: dimension(style.size.width),
            height: dimension(style.size.height),
        },
        min_size: Size {
            width: least(style.min_size.width),
            height: least(style.min_size.height),
        },
        gap: Size {
            width: gap(style.gap.width),
            height: gap(style.gap.height),
        },
        flex_basis: dimension(style.flex_basis),
        flex_grow: style.flex_grow.unwrap_or(0.),
        flex_shrink: style.flex_shrink.unwrap_or(1.),
        ..Default::default()
    }
}

impl Sheet<'_> {
    fn place(&mut self, node: &Node) -> NodeId {
        let style = node.style().map(|id| boxed(&self.styles[id]));
        let style = style.unwrap_or_default();
        if let Some(says) = node.text() {
            let wide = says.chars().count() as f32 * LETTER;
            let text = self.boxes.new_leaf_with_context(style, wide).unwrap();
            self.said.push((text, says.to_owned()));
            return text;
        }
        let drawn_as_a_picture = matches!(node, Node::Image { .. });
        let within: &[Node] = match drawn_as_a_picture {
            true => &[],
            false => node.children(),
        };
        let within: Vec<NodeId> = within.iter().map(|child| self.place(child)).collect();
        self.boxes.new_with_children(style, &within).unwrap()
    }

    fn left_of(&self, node: NodeId) -> f32 {
        let above = self.boxes.parent(node).map_or(0., |up| self.left_of(up));
        above + self.boxes.layout(node).unwrap().location.x
    }
}

fn laid(line: &Line, title: Option<&str>, width: f32) -> Vec<Cell> {
    let (node, styles, _) = view::testing::lower(|cx: &mut Context<()>| {
        cx.time_is(780_000);
        super::line("line", line, title, &Theme::light(), &design::TOUCH)
    });
    let mut sheet = Sheet {
        styles: &styles,
        boxes: TaffyTree::new(),
        said: Vec::new(),
    };
    let line = sheet.place(&node);
    let pane = Style {
        size: Size {
            width: Dimension::length(width),
            height: Dimension::auto(),
        },
        ..Default::default()
    };
    let pane = sheet.boxes.new_with_children(pane, &[line]).unwrap();
    let unbounded = Size {
        width: AvailableSpace::MaxContent,
        height: AvailableSpace::MaxContent,
    };
    (sheet.boxes)
        .compute_layout_with_measure(pane, unbounded, |asked, _, wide, style| {
            let on_one_line = |known: Size<Option<f32>>, _| Size {
                width: known.width.unwrap_or(wide.map_or(0., |wide| *wide)),
                height: known.height.unwrap_or(LETTER),
            };
            taffy::compute_leaf_layout(asked, style, |_, _| 0., on_one_line)
        })
        .unwrap();
    let cell = |(text, says): &(NodeId, String)| {
        let cut_to = sheet.boxes.parent(*text).expect("a word stands in a box");
        let left = sheet.left_of(cut_to);
        Cell {
            says: says.clone(),
            left,
            right: left + sheet.boxes.layout(cut_to).unwrap().size.width,
            whole: says.chars().count() as f32 * LETTER,
        }
    };
    sheet.said.iter().map(cell).collect()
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
    let cells = laid(&held(Hold::Account(21)), Some(LONG), PHONE);
    assert_none_overlap(&cells);
    let [state, whom, title, ago] = &cells[..] else {
        panic!("{cells:#?}");
    };
    let says = [&state.says, &whom.says, &title.says, &ago.says];
    assert_eq!(says, ["Waiting on", "tech", LONG, "13m"]);
    assert!(
        state.is_whole() && whom.is_whole() && ago.is_whole(),
        "{cells:#?}"
    );
    assert!(!title.is_whole(), "{cells:#?}");
}

#[test]
fn what_an_agent_does_and_a_programs_word_are_whole_beside_a_title_cut_short() {
    let working = Stands::Working {
        agent: 21,
        doing: "reading code".into(),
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
}

#[test]
fn a_short_title_leaves_a_long_hold_the_room_it_does_not_need() {
    let cells = laid(&held(Hold::Words(LONG.into())), Some("Refunds"), PHONE);
    assert_none_overlap(&cells);
    let [state, hold, title, ago] = &cells[..] else {
        panic!("{cells:#?}");
    };
    assert!(state.is_whole() && title.is_whole(), "{cells:#?}");
    assert!(!hold.is_whole(), "{cells:#?}");
    let blank = ago.left - (title.left + title.whole);
    assert!(blank < 2. * LETTER, "{cells:#?}");
}

#[test]
fn a_line_with_no_title_takes_its_whole_width_with_its_time_at_the_end() {
    for hold in [Hold::Account(21), Hold::Words(LONG.into())] {
        let cells = laid(&held(hold), None, PHONE);
        assert_none_overlap(&cells);
        assert!(cells[0].is_whole(), "{cells:#?}");
        let ago = cells.last().expect("how long ago");
        assert!((PHONE - ago.right).abs() < 1., "{cells:#?}");
    }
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
}
