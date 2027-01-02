//! The days of a thing, drawn by a view over a fake node: what is said of each, what a press opens, and
//! that a network without a calendar shows nothing.
use abi::open::Open;
use calendar_trait::{Asked, Day, Query as Ask, Reply, Stage};
use serde::{Deserialize, Serialize};
use view::design;
use view::methods::{Capability, ChainHeads, Head, LinkPlace, Query};
use view::testing::TestAppContext;

use super::*;

const CHAIN: &str = "testnet#0a1b2c3d";
const CALENDAR: &str = "ducktape-industries/calendar";
/// Friday 5 February 2027, 10:00 in UTC.
const FRIDAY_TEN: u64 = 1_801_821_600_000;
const DAY: u64 = 86_400_000;

#[derive(Default, Serialize, Deserialize)]
struct Thing {
    #[serde(skip)]
    days: OnDays,
}

impl HasDays for Thing {
    fn on_days(&mut self) -> &mut OnDays {
        &mut self.days
    }
}

impl View for Thing {
    const NAME: &'static str = "Thing";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Link,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<ChainHeads>((), |_, head, cx| {
            cx.time_is(head.expect("a head").time);
        })
        .detach();
        let thing = ducklink::on_chain(CHAIN, "@acme/orders/12").expect("a link");
        read(self, thing, Some(15), cx);
    }
}

impl Render for Thing {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (ladder, theme) = (window.ladder(), *cx.global::<Theme>());
        let begins = ui::begins(&self.days, CHAIN);
        div()
            .children(ui::lines(&self.days, CHAIN, &ladder, &theme, cx))
            .children(begins)
    }
}

fn day(title: &str, starts: &str, from: u64) -> Day {
    Day {
        address: format!("@{CALENDAR}/{}", title.len()),
        title: title.to_owned(),
        starts: starts.to_owned(),
        zone: starts.contains(' ').then(|| "Etc/UTC".to_owned()),
        from,
        to: from + 3_600_000,
        due: None,
        comes_after: false,
    }
}

fn due(stage: Stage) -> Day {
    Day {
        due: Some(Open::from(stage)),
        to: FRIDAY_TEN + DAY,
        ..day("Launch post", "2027-02-05", FRIDAY_TEN)
    }
}

fn with_days(days: Vec<Day>, now: u64) -> (TestAppContext, Theme) {
    let mut cx = TestAppContext::new();
    cx.host().fills(calendar_trait::NAME, Some(CALENDAR));
    cx.host().handle::<Query<Asked>>(move |asked| {
        let Ask::On { things, reader } = asked;
        assert_eq!((things.len(), reader), (1, Some(15)));
        Ok(Reply::On(vec![Open::from(Days {
            days: days.iter().cloned().map(Open::from).collect(),
            more: false,
            begin: format!("@{CALENDAR}/new/12"),
        })]))
    });
    let heads = cx.host().stream::<ChainHeads>();
    let thing = cx.open::<Thing>();
    let theme = cx.update(&thing, |_, _, cx| *cx.global::<Theme>());
    heads.send(Head {
        height: 1,
        time: now,
        ..Head::default()
    });
    cx.run_until_parked();
    (cx, theme)
}

fn shown(days: Vec<Day>, now: u64) -> TestAppContext {
    with_days(days, now).0
}

#[test]
fn a_deadline_turns_red_only_as_it_passes() {
    let deadline = due(stage_open());
    let to = deadline.to;
    let (mut cx, theme) = with_days(vec![deadline], to - 2);
    let heads = cx.host().stream::<ChainHeads>();
    let ink = |cx: &TestAppContext| {
        let words = &cx.node("on-day-0").children()[1];
        let date = &words.children()[0];
        date.style().and_then(|at| cx.styles()[at].text.color)
    };
    let mut renders = cx.renders();
    for (height, time) in [(2, to - 1), (3, to), (4, to + 1)] {
        heads.send(Head {
            height,
            time,
            ..Head::default()
        });
        cx.run_until_parked();
        if time != to {
            assert_eq!(cx.renders(), renders);
        }
        renders = cx.renders();
        assert_eq!(
            ink(&cx),
            Some(if time < to {
                theme.foreground
            } else {
                theme.danger
            })
        );
    }
}

fn stage_open() -> Stage {
    Stage::Unstarted {
        word: "Queued".to_owned(),
    }
}

#[test]
fn a_thing_says_by_when_it_is_due_and_which_meetings_are_about_it() {
    let review = day("Review call", "2027-02-05 10:00", FRIDAY_TEN);
    let launch = Day {
        comes_after: true,
        ..day("Launch", "2027-02-09 10:00", FRIDAY_TEN + 4 * DAY)
    };
    let mut cx = shown(vec![due(stage_open()), review, launch], FRIDAY_TEN - DAY);
    let texts = cx.texts();
    let clock = design::hour(FRIDAY_TEN);
    assert!(
        texts.iter().any(|text| text.starts_with("Due Fri")),
        "{texts:?}"
    );
    assert!(texts.iter().any(|text| text.ends_with(&clock)), "{texts:?}");
    assert!(texts.contains(&"Launch, after it".to_owned()), "{texts:?}");

    cx.simulate_click("on-day-1");
    let review = ducklink::on_chain(CHAIN, "@ducktape-industries/calendar/11").expect("a link");
    assert_eq!(cx.host().visited(LinkPlace::Here), [review]);
}

#[test]
fn what_was_done_says_so_in_the_things_own_word() {
    let done = Stage::Over {
        word: "Cancelled".to_owned(),
        tone: calendar_trait::Tone::Quiet,
    };
    let cx = shown(vec![due(done)], FRIDAY_TEN + 9 * DAY);
    let texts = cx.texts();
    let said = |text: &String| text.starts_with("Cancelled, was due Fri");
    assert!(texts.iter().any(said), "{texts:?}");
}

#[test]
fn the_rest_of_many_days_waits_for_a_press() {
    let days = (0..5).map(|at| {
        let from = FRIDAY_TEN + at * DAY;
        day(&format!("Meeting {at}"), "2027-02-05 10:00", from)
    });
    let mut cx = shown(days.collect(), FRIDAY_TEN - DAY);
    assert!(cx.find("on-day-3").is_none());
    cx.simulate_click("on-days-more");
    cx.run_until_parked();
    assert!(cx.find("on-day-4").is_some());
    assert!(cx.find("on-days-more").is_none());
}

#[test]
fn a_network_without_a_calendar_says_nothing_of_days() {
    let mut cx = TestAppContext::new();
    cx.host().fills(calendar_trait::NAME, None);
    cx.open::<Thing>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), Vec::<String>::new());
}
