//! How far along a task reads under its title, and the press that keeps it on the lock screen: the
//! names in order over the bar, and the control only where the device keeps cards.
use ::task::{StageMark, Stages};
use view::methods::{
    ALL, CardAsk, HostMethods, Hosted, LowerHostCard, Method as _, RaiseHostCard, WatchHostCards,
    refusal,
};

use super::*;

const STAGED: u32 = 1111;

fn staged(status: Status, at: u32) -> TestAppContext {
    let cx = hosted(false);
    cx.host().handle::<Asked<::task::Task>>(move |query| {
        let stage = |name: &str, icon: Option<&str>| StageMark {
            name: name.into(),
            icon: icon.map(str::to_owned),
            color: None,
        };
        match query {
            Query::Task { task: STAGED } => {
                let row = row(STAGED, "출시 노트 쓰기", status, "", 90 * DAY);
                Ok(Reply::Task(Some(row)))
            }
            Query::Stages { task: STAGED } => {
                let all = vec![stage("읽기", Some("📖")), stage("초안", None)];
                Ok(Reply::Stages(Some(Stages { all, at }.into())))
            }
            query => answer(query, false),
        }
    });
    cx
}

fn open_task(cx: &mut TestAppContext) {
    cx.open::<Tasks>();
    cx.host().stream::<HostRoute>().send(STAGED.to_string());
    cx.run_until_parked();
}

fn said_of_the_way(cx: &TestAppContext) -> Option<String> {
    let bar = cx.interactivity("task-stages");
    bar.aria.label.as_ref().map(|label| label.to_string())
}

#[test]
fn a_task_shows_the_stage_it_is_at_and_all_of_them_behind_it_once_done() {
    let mut cx = staged(Status::Active, 1);
    open_task(&mut cx);
    assert!(cx.find("task-stages").is_none());
    press(&mut cx, "task-summary");
    has(&cx, &["📖 읽기", "초안"]);
    assert_eq!(said_of_the_way(&cx).as_deref(), Some("Stage 2 of 2: 초안"));
    let mut cx = staged(Status::Done, 2);
    open_task(&mut cx);
    press(&mut cx, "task-summary");
    assert_eq!(said_of_the_way(&cx).as_deref(), Some("All 2 stages done"));
}

#[test]
fn an_app_from_before_the_cards_is_asked_for_none_and_not_said_to_be_old() {
    let mut cx = staged(Status::Active, 0);
    let of_cards = [
        RaiseHostCard::KIND,
        LowerHostCard::KIND,
        WatchHostCards::KIND,
    ];
    let kinds = ALL.iter().filter(|kind| !of_cards.contains(kind));
    let before = Hosted {
        level: 96,
        kinds: kinds.map(|kind| (*kind).to_owned()).collect(),
    };
    cx.host().handle::<HostMethods>(move |_| Ok(before.clone()));
    cx.host()
        .refuse::<WatchHostCards>(refusal::UNKNOWN_REQUEST, "no such request");
    open_task(&mut cx);
    press(&mut cx, "task-summary");
    assert!(cx.find("task-stages").is_some());
    details(&mut cx);
    assert!(cx.find("task-card").is_none());
    assert!(cx.host().requests::<WatchHostCards>().is_empty());
    assert!(cx.find("older-host").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_press_puts_the_task_on_the_lock_screen_and_the_next_takes_it_off() {
    let mut cx = staged(Status::Active, 0);
    cx.host().handle::<RaiseHostCard>(|_| Ok(()));
    cx.host().handle::<LowerHostCard>(|_| Ok(()));
    let up = cx.host().stream::<WatchHostCards>();
    open_task(&mut cx);
    up.send(Vec::new());
    cx.run_until_parked();
    details(&mut cx);
    has(&cx, &["Show on the lock screen"]);
    cx.simulate_click("task-card");
    cx.run_until_parked();
    let path = vec![STAGED.to_string()];
    let ask = view::ProgressAsk::of(Query::LinkProgress, Reply::LinkProgress);
    let card = CardAsk {
        path: path.clone(),
        query: ask.query,
        reply: ask.reply,
    };
    assert_eq!(cx.host().requests::<RaiseHostCard>(), [card]);
    up.send(vec![path.clone()]);
    cx.run_until_parked();
    has(&cx, &["Take off the lock screen"]);
    cx.simulate_click("task-card");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<LowerHostCard>(), [path]);
}

#[test]
fn a_card_the_device_refuses_says_why_and_a_finished_task_offers_none() {
    let mut cx = staged(Status::Active, 0);
    let why = "Turn on Live Activities for ducktape in Settings.";
    cx.host()
        .refuse::<RaiseHostCard>(refusal::CONSENT_REFUSED, why);
    let up = cx.host().stream::<WatchHostCards>();
    open_task(&mut cx);
    up.send(Vec::new());
    cx.run_until_parked();
    details(&mut cx);
    cx.simulate_click("task-card");
    cx.run_until_parked();
    has(&cx, &[why]);
    let mut cx = staged(Status::Done, 2);
    let up = cx.host().stream::<WatchHostCards>();
    open_task(&mut cx);
    up.send(Vec::new());
    cx.run_until_parked();
    details(&mut cx);
    assert!(cx.find("task-card").is_none());
}
