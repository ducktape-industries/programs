//! What rings the account, on both designs: the step kept, one picked and sent whole, and a refusal
//! that puts back what stood.
use super::*;
use conversations_contract::PROGRAM as MESSAGES;
use notifications_contract::{AlertOf, Contract as Notifications, Op, Reason};

pub(super) fn kept(cx: &TestAppContext, asked: &'static [(&'static str, &'static str)]) {
    cx.host().handle::<Query<Notifications>>(move |q| match q {
        notifications_contract::Query::Alerts { account: 7, .. } => {
            let items = asked.iter().map(|(program, reason)| AlertOf {
                program: (*program).into(),
                reason: Reason::Defined((*reason).into()),
            });
            Ok(notifications_contract::Reply::Alerts(
                notifications_contract::PageResponse {
                    height: 42,
                    items: items.collect(),
                    next: None,
                },
            ))
        }
        q => panic!("only what the account asked for: {q:?}"),
    });
}

fn opened(touch: bool, asked: &'static [(&'static str, &'static str)]) -> TestAppContext {
    let mut cx = fixture("ready", false);
    kept(&cx, asked);
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    let way = if touch { "strip" } else { "nav" };
    cx.simulate_click(&format!("settings/{way}/notifications"));
    cx.run_until_parked();
    cx
}

fn picked(cx: &TestAppContext) -> Vec<&'static str> {
    let on = |step: &&str| {
        let row = cx.interactivity(&format!("settings/notifications/{step}"));
        row.aria.toggled == Some(view::Toggled::True)
    };
    let steps = ["called", "answers", "everything"];
    steps.into_iter().filter(on).collect()
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Notifications>>()
}

fn asking(reasons: &[&str]) -> Op {
    let named = |name: &&str| Reason::Defined((*name).into());
    Op::AlertMeOf {
        program: MESSAGES.into(),
        reasons: reasons.iter().map(named).collect(),
    }
}

#[test]
fn whoever_chose_nothing_is_rung_only_by_what_calls_them_and_picks_answers_in_one_press() {
    for touch in [false, true] {
        let mut cx = opened(touch, &[("somebody-elses", "thread")]);
        assert_eq!(picked(&cx), ["called"], "touch {touch}");
        cx.host()
            .handle::<Submit<Notifications>>(|_| Ok(view::testing::applied(Vec::new())));
        cx.simulate_click("settings/notifications/answers");
        cx.run_until_parked();
        assert_eq!(sent(&cx), [asking(&["thread"])], "touch {touch}");
        assert_eq!(picked(&cx), ["answers"], "touch {touch}");
    }
}

#[test]
fn the_step_kept_stands_whichever_way_it_was_asked_for() {
    let answers = opened(false, &[(MESSAGES, "thread")]);
    assert_eq!(picked(&answers), ["answers"]);
    let all = &[
        (MESSAGES, "thread"),
        (MESSAGES, "here"),
        (MESSAGES, "listen"),
    ];
    let mut everything = opened(false, all);
    assert_eq!(picked(&everything), ["everything"]);
    everything
        .host()
        .handle::<Submit<Notifications>>(|_| Ok(view::testing::applied(Vec::new())));
    everything.simulate_click("settings/notifications/called");
    everything.run_until_parked();
    assert_eq!(sent(&everything), [asking(&[])]);
    let none_of_them = opened(false, &[(MESSAGES, "watch")]);
    assert!(picked(&none_of_them).is_empty());
}

#[test]
fn a_step_on_its_way_stands_and_one_refused_gives_way_to_what_is_kept() {
    let mut cx = opened(false, &[]);
    cx.host().never::<Submit<Notifications>>();
    cx.simulate_click("settings/notifications/answers");
    cx.run_until_parked();
    assert_eq!(picked(&cx), ["answers"]);
    cx.simulate_click("settings/notifications/everything");
    cx.run_until_parked();
    assert_eq!(sent(&cx).len(), 1, "one write is out at a time");

    let mut cx = opened(false, &[]);
    cx.host()
        .refuse::<Submit<Notifications>>("unauthorized", "This key may not choose.");
    cx.simulate_click("settings/notifications/answers");
    cx.run_until_parked();
    assert_eq!(picked(&cx), ["called"]);
    assert!(
        cx.find("settings/notifications/refused").is_some(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn the_arrows_walk_the_steps_and_enter_picks_the_one_they_stand_on() {
    let mut cx = opened(false, &[]);
    cx.host()
        .handle::<Submit<Notifications>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_focus("settings/notifications/steps");
    cx.simulate_key_down("settings/notifications/steps", "down");
    cx.run_until_parked();
    assert!(sent(&cx).is_empty(), "a walk is no pick");
    assert_eq!(picked(&cx), ["called"]);
    cx.simulate_key_down("settings/notifications/steps", "enter");
    cx.run_until_parked();
    assert_eq!(sent(&cx), [asking(&["thread"])]);
}

#[test]
fn what_the_node_does_not_answer_is_said_and_asked_again() {
    let mut cx = fixture("ready", false);
    cx.host()
        .refuse::<Query<Notifications>>("unavailable", "Your choice can't be read.");
    cx.simulate_click("settings/nav/notifications");
    cx.run_until_parked();
    assert!(
        cx.has_text("Your choice can't be read."),
        "{:?}",
        cx.texts()
    );
    kept(&cx, &[(MESSAGES, "thread")]);
    cx.simulate_click("settings/notifications-retry");
    cx.run_until_parked();
    assert_eq!(picked(&cx), ["answers"]);
}

#[test]
fn a_key_with_no_account_is_offered_no_step() {
    let cx = fixture("unregistered", false);
    assert!(cx.find("settings/nav/notifications").is_none());
}
