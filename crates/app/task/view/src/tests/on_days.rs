//! On which days an opened task stands in the network's calendar: said under its title and opened from
//! there, with the press that puts it on one. A network without a calendar shows neither.
use calendar_trait::{Asked as OnAsked, Day, Days as OnDays, Query as Ask, Reply as Told, Stage};

use super::waits::{EDDY, open_task, seat};
use super::*;

const CALENDAR: &str = "ducktape-industries/calendar";
const DUE: u32 = 1111;

fn standing(touch: bool) -> TestAppContext {
    let mut cx = hosted(false);
    cx.host().fills(calendar_trait::NAME, Some(CALENDAR));
    cx.host().handle::<Asked<OnAsked>>(|query| {
        let Ask::On { things, reader } = query;
        assert!(things[0].ends_with("/task/1111"), "{things:?}");
        assert_eq!(reader, Some(EDDY));
        let due = Day {
            address: format!("@{CALENDAR}/7"),
            title: "Launch".into(),
            starts: "1970-04-12".into(),
            zone: None,
            from: NOW + DAY,
            to: NOW + 2 * DAY,
            due: Some(Open::from(Stage::Unstarted {
                word: "Queued".into(),
            })),
            comes_after: false,
        };
        let review = Day {
            address: format!("@{CALENDAR}/8"),
            title: "Review call".into(),
            due: None,
            ..due.clone()
        };
        Ok(Told::On(vec![Open::from(OnDays {
            days: vec![Open::from(due), Open::from(review)],
            more: false,
            begin: format!("@{CALENDAR}/new/a-task"),
        })]))
    });
    cx.open::<Tasks>();
    seat(&mut cx, Some(EDDY), touch);
    open_task(&mut cx, DUE);
    cx
}

fn link(tail: &str) -> String {
    ducklink::on_chain("example#0a1b2c3d", &format!("@{CALENDAR}/{tail}")).expect("a link")
}

#[test]
fn a_task_says_by_when_it_is_due_and_opens_its_day() {
    for touch in [false, true] {
        let mut cx = standing(touch);
        let texts = cx.texts();
        assert!(
            texts.iter().any(|text| text.starts_with("Due Sun")),
            "{texts:?}"
        );
        press(&mut cx, "on-day-0");
        assert_eq!(cx.host().visited(LinkPlace::Here), [link("7")]);
    }
}

#[test]
fn the_meetings_about_a_task_stand_in_what_its_head_unfolds() {
    for touch in [false, true] {
        let mut cx = standing(touch);
        assert!(!cx.texts().contains(&"Review call".to_owned()));
        press(&mut cx, "task-summary");
        assert!(cx.texts().contains(&"Review call".to_owned()));
        press(&mut cx, "on-day-1");
        assert_eq!(cx.host().visited(LinkPlace::Here), [link("8")]);
    }
}

#[test]
fn a_task_is_put_on_a_day_from_its_details() {
    let mut cx = standing(false);
    details(&mut cx);
    press(&mut cx, "task-put-on-a-day");
    assert_eq!(cx.host().visited(LinkPlace::Here), [link("new/a-task")]);
}

#[test]
fn a_network_without_a_calendar_offers_no_day() {
    let mut cx = routed(false, "1111");
    details(&mut cx);
    assert!(cx.find("task-put-on-a-day").is_none());
    assert!(cx.find("on-days").is_none());
}
