//! What notifies the account, on both designs: the step kept, one picked and sent whole, the programs there are
//! to turn off and one turned off and on, a refusal that puts back what stood, and the screen in a frame of
//! another's.
use super::*;
use notifications_contract::{AlertOf, Contract as Attribution, Op, Query as Asks, Reply, Teller};
use notifier_trait::Reason;
use store::PageResponse;
use view::methods::{BlobSection, Framing, FramingGiven, Query, Sectioned, Submit};
use view::testing::TestAppContext;
use view::wire::manifest::MANIFEST_SECTION;

const MESSAGES: &str = "acme/talks";
const MAIL: &str = "acme/mail";
const DELIVERIES: &str = "ben/deliveries";
const CALLS: &str = "acme/calls";
const ME: u64 = 7;

type Told = &'static [(&'static str, bool, bool)];

fn kept(cx: &TestAppContext, asked: &'static [(&'static str, &'static str)]) {
    told_by(cx, asked, &[]);
}

fn told_by(cx: &TestAppContext, asked: &'static [(&'static str, &'static str)], tellers: Told) {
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
            Asks::Tellers { account: ME, .. } => {
                let items = tellers.iter().map(|&(program, rings, quiet)| {
                    let program = program.into();
                    let teller = Teller {
                        program,
                        rings,
                        quiet,
                    };
                    teller.into()
                });
                Ok(Reply::Tellers(PageResponse {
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
    listing(touch, asked, &[])
}

fn listing(
    touch: bool,
    asked: &'static [(&'static str, &'static str)],
    tellers: Told,
) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.open::<Alerts>();
    told_by(&cx, asked, tellers);
    cx.host().runs(&[MAIL]);
    cx.host().handle::<BlobSection>(|asked| {
        let is_the_manifest = asked.name == MANIFEST_SECTION;
        let manifest = || view::testing::manifest_naming("Email", &[]);
        Ok(Some(Sectioned {
            section: is_the_manifest.then(manifest),
        }))
    });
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

fn is_on(cx: &TestAppContext, program: &str) -> bool {
    let switch = cx.interactivity(&switch(program));
    switch.aria.toggled == Some(view::Toggled::True)
}

fn switch(program: &str) -> String {
    format!("rings/of/{program}/switch")
}

fn keeping_quiet(program: &str, quiet: bool) -> Op {
    Op::KeepQuiet {
        program: program.into(),
        quiet,
    }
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

#[test]
fn each_program_that_told_somebody_has_a_switch_by_its_name_and_is_turned_off_and_on_in_one_press()
{
    const TELLERS: Told = &[
        (MESSAGES, false, false),
        (MAIL, false, false),
        (DELIVERIES, false, true),
    ];
    for touch in [false, true] {
        let mut cx = listing(touch, &[], TELLERS);
        let texts = cx.texts();
        let at = |name: &str| texts.iter().position(|text| text == name);
        assert!(at("deliveries") < at("Email"), "{texts:?}");
        assert!(at("deliveries").is_some(), "{texts:?}");
        let on = [MESSAGES, MAIL, DELIVERIES].map(|program| is_on(&cx, program));
        assert_eq!(on, [true, true, false], "touch {touch}");
        cx.host()
            .handle::<Submit<Attribution>>(|_| Ok(view::testing::applied(Vec::new())));
        cx.simulate_click(&switch(MAIL));
        cx.simulate_click(&switch(DELIVERIES));
        cx.run_until_parked();
        assert_eq!(
            sent(&cx),
            [keeping_quiet(MAIL, true), keeping_quiet(DELIVERIES, false)],
            "touch {touch}"
        );
        assert!(!is_on(&cx, MAIL));
        assert!(is_on(&cx, DELIVERIES));
        assert_eq!(picked(&cx), ["called"], "the messages are as they were");
    }
}

#[test]
fn messages_turned_off_put_the_steps_away_and_turned_on_bring_back_the_one_kept() {
    let mut cx = listing(false, &[(MESSAGES, "thread")], &[(MESSAGES, false, true)]);
    assert!(!is_on(&cx, MESSAGES));
    assert!(cx.find("rings/steps").is_none());
    assert!(cx.has_text("Nothing rings, not even a message that tags you"));
    cx.host()
        .handle::<Submit<Attribution>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_click(&switch(MESSAGES));
    cx.run_until_parked();
    assert_eq!(sent(&cx), [keeping_quiet(MESSAGES, false)]);
    assert_eq!(picked(&cx), ["answers"]);
}

#[test]
fn a_program_that_rings_says_so_and_what_turning_it_off_does() {
    let mut cx = listing(true, &[], &[(CALLS, true, false), (MAIL, false, false)]);
    assert!(cx.has_text("Can ring like a call"), "{:?}", cx.texts());
    cx.host().never::<Submit<Attribution>>();
    cx.simulate_click(&switch(CALLS));
    cx.run_until_parked();
    assert!(cx.has_text("Not even a call rings"), "{:?}", cx.texts());
    cx.simulate_click(&switch(CALLS));
    cx.simulate_click(&switch(MAIL));
    cx.run_until_parked();
    assert_eq!(
        sent(&cx),
        [keeping_quiet(CALLS, true), keeping_quiet(MAIL, true)],
        "one write of a program is out at a time, and holds back no other's"
    );
}

#[test]
fn a_switch_refused_goes_back_and_says_why_beside_itself() {
    let mut cx = listing(false, &[], &[(MAIL, false, false)]);
    cx.host()
        .refuse::<Submit<Attribution>>("unauthorized", "This key may not choose.");
    cx.simulate_click(&switch(MAIL));
    cx.run_until_parked();
    assert!(is_on(&cx, MAIL));
    assert!(cx.find("rings/refused").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_network_where_nothing_was_told_yet_says_when_an_app_comes_to_stand_here() {
    let cx = listing(true, &[], &[]);
    let joins = "An app joins this list once it has notified somebody here.";
    assert!(cx.has_text(joins), "{:?}", cx.texts());
    let texts = cx.texts();
    let says_what_off_means = texts
        .iter()
        .any(|text| text.starts_with("An app that's off"));
    assert!(!says_what_off_means, "{texts:?}");
}
