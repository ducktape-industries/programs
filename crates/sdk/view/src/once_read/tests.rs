//! A refusal drawn by a view of its own, against a fake host whose clock the test beats.
use crate::prelude::*;
use crate::testing::{StreamSender, TestAppContext};
use serde::{Deserialize, Serialize};

const SHORT: &str = "Not yours";
const BEATS_OF_A_SHORT_ONE: usize = 5;
const LONG: &str =
    "The team is set up, but Ada was not told of it: her account answers nobody here.";

#[derive(Default, Serialize, Deserialize)]
struct Page {
    refused: Vec<String>,
}

impl View for Page {
    const NAME: &'static str = "Page";
    const CAPABILITIES: &'static [Capability] = &[Capability::Clock];
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, ladder) = (*cx.global::<Theme>(), window.ladder());
        let lines = self.refused.clone().into_iter().map(|said| {
            let of = said.clone();
            let goes = cx.listener(move |page: &mut Self, _: &(), _, cx| {
                page.refused.retain(|said| *said != of);
                cx.notify();
            });
            let line = design::goes_line(
                "line",
                said.clone(),
                said.clone(),
                div(),
                &ladder,
                &theme,
                goes,
            );
            div().id(said).child(line)
        });
        div().id("page").children(lines)
    }
}

struct Opened {
    cx: TestAppContext,
    page: Entity<Page>,
    clock: StreamSender<ClockTicks>,
}

impl Opened {
    fn new() -> Self {
        let mut cx = TestAppContext::new();
        let clock = cx.host().stream::<ClockTicks>();
        let page = cx.open::<Page>();
        cx.run_until_parked();
        Self { cx, page, clock }
    }

    fn says(&mut self, refused: &[&str]) {
        let refused = refused.iter().map(|said| (*said).to_owned()).collect();
        self.cx.update(&self.page, |page, _, cx| {
            page.refused = refused;
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn beats(&mut self, many: usize) {
        self.cx.simulate_seconds(many);
    }
}

#[test]
fn what_was_refused_goes_by_itself_once_it_was_read_and_the_clock_with_it() {
    let mut opened = Opened::new();
    assert!(!opened.clock.subscribed(), "nothing is up");
    opened.says(&[SHORT]);
    opened.beats(BEATS_OF_A_SHORT_ONE - 1);
    assert!(opened.cx.has_text(SHORT));
    opened.beats(1);
    assert!(!opened.cx.has_text(SHORT));
    assert!(
        opened.page.read(|page| page.refused.is_empty()),
        "the view let go of it"
    );
    assert!(!opened.clock.subscribed());
}

#[test]
fn its_cross_takes_it_down_at_once() {
    let mut opened = Opened::new();
    opened.says(&[SHORT]);
    opened.cx.simulate_click("line-dismiss");
    opened.cx.run_until_parked();
    assert!(!opened.cx.has_text(SHORT));
    assert!(!opened.clock.subscribed());
}

#[test]
fn longer_words_stand_longer_and_each_line_for_its_own_time() {
    let mut opened = Opened::new();
    opened.says(&[SHORT, LONG]);
    opened.beats(BEATS_OF_A_SHORT_ONE);
    assert!(!opened.cx.has_text(SHORT));
    assert!(opened.cx.has_text(LONG));
    opened.beats(1);
    assert!(!opened.cx.has_text(LONG));
}

#[test]
fn the_same_words_come_up_anew_for_their_whole_time() {
    let mut opened = Opened::new();
    opened.says(&[SHORT]);
    opened.beats(BEATS_OF_A_SHORT_ONE - 1);
    opened.says(&[]);
    opened.says(&[SHORT]);
    opened.beats(BEATS_OF_A_SHORT_ONE - 1);
    assert!(opened.cx.has_text(SHORT));
    opened.beats(1);
    assert!(!opened.cx.has_text(SHORT));
}

#[test]
fn a_pane_nobody_sees_keeps_what_came_until_it_is_drawn_again() {
    let mut opened = Opened::new();
    opened.says(&[SHORT]);
    opened.beats(1);
    opened.cx.simulate_drawn(false);
    opened.cx.run_until_parked();
    assert!(!opened.clock.subscribed());
    opened.cx.simulate_drawn(true);
    opened.cx.run_until_parked();
    opened.beats(BEATS_OF_A_SHORT_ONE - 2);
    assert!(opened.cx.has_text(SHORT));
    opened.beats(1);
    assert!(!opened.cx.has_text(SHORT));
}

#[test]
fn a_host_that_gives_no_clock_leaves_it_up_for_its_reader_to_put_away() {
    let mut opened = Opened::new();
    opened.says(&[SHORT]);
    opened
        .clock
        .refuse("undeclared_capability", "this view follows no clock");
    opened.cx.run_until_parked();
    assert!(opened.cx.has_text(SHORT));
    let asked = opened.cx.host().requests::<ClockTicks>().len();
    assert_eq!(asked, 1, "a refusal is asked about once");
    opened.cx.simulate_click("line-dismiss");
    opened.cx.run_until_parked();
    assert!(!opened.cx.has_text(SHORT));
}
