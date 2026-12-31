//! What rings the account, on both designs: the step kept, one picked and sent whole, a refusal that puts back
//! what stood, and the screen in a frame of another's.
use super::*;
use notifications_contract::{AlertOf, Contract as Attribution, Op, Query as Asks, Reply};
use notifier_trait::Reason;
use store::PageResponse;
use view::methods::{Framing, FramingGiven, Query, Submit};
use view::testing::TestAppContext;

const MESSAGES: &str = "acme/talks";
const ME: u64 = 7;

fn kept(cx: &TestAppContext, asked: &'static [(&'static str, &'static str)]) {
    cx.host().fills(messaging_trait::NAME, Some(MESSAGES));
    cx.host()
        .handle::<Query<Attribution>>(move |query| match query {
            Asks::Alerts { account: ME, .. } => {
                let items = asked.iter().map(|(program, reason)| AlertOf {
                    program: (*program).into(),
                    reason: Reason::Defined((*reason).into()),
                });
                Ok(Reply::Alerts(PageResponse {
                    height: 42,
                    items: items.collect(),
                    next: None,
                }))
            }
            query => panic!("only what the account asked for: {query:?}"),
        });
}

fn seated(cx: &mut TestAppContext, account: Option<u64>) {
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        account,
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
}

fn opened(touch: bool, asked: &'static [(&'static str, &'static str)]) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.open::<Alerts>();
    kept(&cx, asked);
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    seated(&mut cx, Some(ME));
    cx
}

fn picked(cx: &TestAppContext) -> Vec<&'static str> {
    let on = |step: &&str| {
        let row = cx.interactivity(&format!("rings/{step}"));
        row.aria.toggled == Some(view::Toggled::True)
    };
    let steps = ["called", "answers", "everything"];
    steps.into_iter().filter(on).collect()
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Attribution>>()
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
            .handle::<Submit<Attribution>>(|_| Ok(view::testing::applied(Vec::new())));
        cx.simulate_click("rings/answers");
        cx.run_until_parked();
        assert_eq!(sent(&cx), [asking(&["thread"])], "touch {touch}");
        assert_eq!(picked(&cx), ["answers"], "touch {touch}");
    }
}

#[test]
fn korean_choices_say_which_replies_and_room_messages_are_added() {
    for touch in [false, true] {
        let mut cx = opened(touch, &[]);
        cx.simulate_locale(&["ko"]);
        cx.run_until_parked();
        cx.host()
            .handle::<Submit<Attribution>>(|_| Ok(view::testing::applied(Vec::new())));
        cx.simulate_click("rings/answers");
        cx.run_until_parked();
        for text in [
            "멘션과 직접 받은 연락만",
            "참여한 대화의 답글까지",
            "참여한 스레드, 페이지, 할 일에 답글이 달리면 멘션이 없어도 알립니다.",
            "대화방 알림과 @here까지",
            "알림을 ‘전체’로 설정한 방의 모든 메시지와 @here 멘션도 알립니다.",
            "알림을 꺼 둔 방에서는 어떤 옵션을 선택해도 알림이 오지 않습니다.",
        ] {
            assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
        }
        assert_eq!(sent(&cx), [asking(&["thread"])]);
        assert_eq!(picked(&cx), ["answers"]);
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
        .handle::<Submit<Attribution>>(|_| Ok(view::testing::applied(Vec::new())));
    everything.simulate_click("rings/called");
    everything.run_until_parked();
    assert_eq!(sent(&everything), [asking(&[])]);
    let none_of_them = opened(false, &[(MESSAGES, "watch")]);
    assert!(picked(&none_of_them).is_empty());
}

#[test]
fn a_step_on_its_way_stands_and_one_refused_gives_way_to_what_is_kept() {
    let mut cx = opened(false, &[]);
    cx.host().never::<Submit<Attribution>>();
    cx.simulate_click("rings/answers");
    cx.run_until_parked();
    assert_eq!(picked(&cx), ["answers"]);
    cx.simulate_click("rings/everything");
    cx.run_until_parked();
    assert_eq!(sent(&cx).len(), 1, "one write is out at a time");

    let mut cx = opened(false, &[]);
    cx.host()
        .refuse::<Submit<Attribution>>("unauthorized", "This key may not choose.");
    cx.simulate_click("rings/answers");
    cx.run_until_parked();
    assert_eq!(picked(&cx), ["called"]);
    assert!(cx.find("rings/refused").is_some(), "{:?}", cx.texts());
}

#[test]
fn the_arrows_walk_the_steps_and_enter_picks_the_one_they_stand_on() {
    let mut cx = opened(false, &[]);
    cx.host()
        .handle::<Submit<Attribution>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_focus("rings/steps");
    cx.simulate_key_down("rings/steps", "down");
    cx.run_until_parked();
    assert!(sent(&cx).is_empty(), "a walk is no pick");
    assert_eq!(picked(&cx), ["called"]);
    cx.simulate_key_down("rings/steps", "enter");
    cx.run_until_parked();
    assert_eq!(sent(&cx), [asking(&["thread"])]);
}

#[test]
fn what_the_node_does_not_answer_is_said_and_asked_again() {
    let mut cx = TestAppContext::new();
    cx.open::<Alerts>();
    cx.host()
        .refuse::<Query<Attribution>>("unavailable", "Your choice can't be read.");
    seated(&mut cx, Some(ME));
    let said = cx.has_text("Your choice can't be read.");
    assert!(said, "{:?}", cx.texts());
    kept(&cx, &[(MESSAGES, "thread")]);
    cx.run_until_parked();
    cx.simulate_click("rings-retry");
    cx.run_until_parked();
    assert_eq!(picked(&cx), ["answers"]);
}

#[test]
fn a_reader_with_no_account_is_offered_no_step_and_told_why() {
    let mut cx = TestAppContext::new();
    cx.open::<Alerts>();
    kept(&cx, &[]);
    let key = KeyState::Open("abcd".into());
    cx.host().stream::<WatchKey>().send(key);
    seated(&mut cx, None);
    assert!(cx.find("rings/steps").is_none());
    assert!(cx.find("rings-nobody").is_some(), "{:?}", cx.texts());
}

#[test]
fn in_a_frame_of_anothers_screen_the_steps_stand_without_a_title() {
    let mut cx = TestAppContext::new();
    cx.open::<Alerts>();
    kept(&cx, &[]);
    cx.host().stream::<FramingGiven>().send(Framing {
        layout: FrameLayout::Fit,
        ..Framing::default()
    });
    seated(&mut cx, Some(ME));
    assert!(cx.find("rings/steps").is_some());
    assert!(cx.find("rings-title").is_none());
}
