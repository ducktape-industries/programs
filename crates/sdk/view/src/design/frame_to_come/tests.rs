use super::*;
use crate::design::{LinkCard, LinkShows, READ_UNSEEN_MS, link_card};
use crate::testing::TestAppContext;
use crate::wire;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const PLAN: &str = "duck://example-0a1b2c3d/@ducktape-industries/pages/7";
const DOOR: &str = "duck://example-0a1b2c3d/@ducktape-industries/task/8";

#[derive(Default, Serialize, Deserialize)]
struct Board {
    links: Vec<String>,
    unfolded: BTreeSet<usize>,
    is_whole: bool,
}

impl View for Board {
    const NAME: &'static str = "Board";
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self {
            links: vec![PLAN.to_owned(), DOOR.to_owned()],
            ..Self::default()
        }
    }
}

impl Render for Board {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cards = self.links.iter().enumerate().map(|(at, link)| {
            let unfolded = self.unfolded.contains(&at);
            let deps = (link.clone(), unfolded, self.is_whole);
            cx.memo(format!("row-{at}"), deps, move |board, window, cx| {
                let toggle = cx.listener(move |board: &mut Self, _: &ClickEvent, _, cx| {
                    if !board.unfolded.remove(&at) {
                        board.unfolded.insert(at);
                    }
                    cx.notify();
                });
                let card = LinkCard {
                    link: &board.links[at],
                    label: Some("Plan"),
                    caption: Some("Pages"),
                    standing: None,
                    unfolded: board.unfolded.contains(&at),
                    shows: match board.is_whole {
                        true => LinkShows::Whole,
                        false => LinkShows::Framed(|_| px(300.)),
                    },
                    arriving: false,
                    slim: false,
                };
                let theme = crate::Theme::light();
                let id = format!("card-{at}");
                link_card(&id, card, &window.ladder(), &theme, toggle, |_, _, _| {})
            })
        });
        div().id("board").children(cards)
    }
}

struct Unfolded {
    cx: TestAppContext,
    board: Entity<Board>,
}

impl Unfolded {
    fn new() -> Self {
        let mut cx = TestAppContext::new();
        let board = cx.open::<Board>();
        let mut unfolded = Self { cx, board };
        unfolded.press(0);
        unfolded
    }

    fn press(&mut self, card: usize) {
        self.cx.simulate_click(&format!("card-{card}-unfold"));
        self.cx.run_until_parked();
    }

    fn host_lays_the_frame_out(&mut self, card: usize, tall: f32, top: f32) {
        let sensor = format!("card-{card}-opens");
        self.cx.simulate_bounds(&sensor, (0., top), (400., tall));
        self.cx.run_until_parked();
    }

    fn says_it_is_on_its_way(&self, card: usize) -> bool {
        let button = self.cx.node(&format!("card-{card}-unfold"));
        let turns = glyphs(button)
            .iter()
            .any(|glyph| glyph.contains("loader-circle"));
        let aria = &button.interactivity().expect("a button").aria;
        assert_eq!(aria.busy, turns, "it says to a reader what it shows");
        let hears = self.cx.find(&format!("card-{card}-opens")).is_some();
        assert_eq!(
            hears, turns,
            "it is told of every move only while it is on its way"
        );
        turns
    }
}

fn glyphs(node: &wire::Node) -> Vec<String> {
    match node {
        wire::Node::Svg {
            source: wire::SvgSource::Asset(path),
            ..
        } => vec![path.clone()],
        _ => node.children().iter().flat_map(glyphs).collect(),
    }
}

#[test]
fn a_card_says_that_its_frame_is_on_its_way_until_the_frame_has_a_height() {
    for is_whole in [false, true] {
        let mut at = Unfolded::new();
        at.cx.update(&at.board, |board, _, cx| {
            board.is_whole = is_whole;
            cx.notify();
        });
        at.cx.run_until_parked();
        assert!(at.says_it_is_on_its_way(0), "from the press on");
        assert!(!at.says_it_is_on_its_way(1), "and no card that is folded");
        at.host_lays_the_frame_out(0, 1., 80.);
        at.host_lays_the_frame_out(0, 1., 40.);
        assert!(
            at.says_it_is_on_its_way(0),
            "a frame that holds nothing yet"
        );
        at.host_lays_the_frame_out(0, 180., 40.);
        assert!(!at.says_it_is_on_its_way(0));
        let button = at.cx.node("card-0-unfold");
        assert_eq!(glyphs(button), ["icons/chevron-down.svg"]);
    }
}

#[test]
fn a_cards_foot_comes_with_its_frame_so_that_what_is_under_the_card_moves_once() {
    let mut at = Unfolded::new();
    let foot = |at: &Unfolded| at.cx.style("card-0-set-in").padding.bottom;
    at.host_lays_the_frame_out(0, 1., 80.);
    assert_eq!(foot(&at), None);
    at.host_lays_the_frame_out(0, 180., 80.);
    assert!(foot(&at).is_some());
}

#[test]
fn a_card_whose_view_stopped_waits_for_nothing() {
    let mut at = Unfolded::new();
    at.cx.simulate_frame_stopped("card-0", "out of fuel");
    at.cx.run_until_parked();
    assert!(!at.says_it_is_on_its_way(0));
}

#[test]
fn a_card_folded_on_its_way_or_open_begins_again_as_it_is_unfolded() {
    let mut at = Unfolded::new();
    at.press(0);
    assert!(!at.says_it_is_on_its_way(0));
    for _ in 0..2 {
        at.press(0);
        assert!(at.says_it_is_on_its_way(0));
        at.host_lays_the_frame_out(0, 180., 40.);
        assert!(!at.says_it_is_on_its_way(0));
        at.press(0);
        assert!(!at.says_it_is_on_its_way(0));
    }
}

#[test]
fn a_card_that_comes_to_show_another_link_waits_for_that_one() {
    let mut at = Unfolded::new();
    at.host_lays_the_frame_out(0, 180., 40.);
    at.cx.update(&at.board, |board, _, cx| {
        board.links[0] = DOOR.to_owned();
        cx.notify();
    });
    at.cx.run_until_parked();
    assert!(at.says_it_is_on_its_way(0));
}

#[test]
fn a_frame_that_opens_draws_its_own_card_again_and_no_other() {
    let mut at = Unfolded::new();
    at.press(1);
    at.cx.memo_checks(false);
    let drawn = at.cx.renders();
    at.host_lays_the_frame_out(0, 1., 40.);
    assert_eq!(at.cx.renders(), drawn, "a move of what is on its way");
    at.host_lays_the_frame_out(0, 180., 40.);
    assert_eq!(at.cx.memos_lowered(), ["row-0"]);
    assert!(at.says_it_is_on_its_way(1));
}

#[test]
fn a_wait_of_a_moment_shows_no_sign_and_the_arrow_stands_until_the_sign_does() {
    let at = Unfolded::new();
    let button = at.cx.node("card-0-unfold");
    let enter = |key: &str| {
        let node = at.cx.node(key).interactivity().expect("it moves");
        let motion = node.motion.as_deref().expect("a motion");
        motion.enter.clone().expect("an entrance")
    };
    let (arrow, sign) = (enter("until-it-lasts"), enter("lasts"));
    assert_eq!(arrow.timing, sign.timing);
    assert_eq!(arrow.timing.delay_ms, READ_UNSEEN_MS);
    assert_eq!(at.cx.style("until-it-lasts").opacity, Some(0.));
    assert_eq!(glyphs(button).len(), 2);
}
