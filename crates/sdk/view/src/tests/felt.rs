//! What the kit tells the hand for every view: a thing turned on or off, one picked of several, a press
//! held to what it opens, and once a press an op that did not go.
use serde::{Deserialize, Serialize};

use crate::design;
use crate::host::Error;
use crate::methods::{
    Call, Capability, Haptic, HostHaptic, HostSession, NamedSubmit, Session, Submitted, refusal,
};
use crate::prelude::*;
use crate::testing::TestAppContext;
use crate::{Role, View};

#[derive(Default, Serialize, Deserialize)]
struct Pane {
    on: bool,
    says_its_own: bool,
    picked: usize,
    holds: bool,
    held: bool,
}

struct Looked;

impl crate::EventEmitter<Looked> for Pane {}

impl View for Pane {
    const NAME: &'static str = "Pane";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Op];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let itself = cx.entity();
        cx.subscribe(&itself, |_, _, _: &Looked, cx| send(cx.host(), cx))
            .detach();
    }
}

fn send(host: Host, cx: &mut Context<Pane>) {
    let call = Call {
        target: "shop".into(),
        body: Vec::new(),
    };
    let sent = host.ask::<NamedSubmit>(call);
    cx.spawn(async move |_, _| {
        let _ = sent.await;
    })
    .detach();
}

impl Render for Pane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, ladder) = (Theme::light(), design::ladder(window.touch()));
        let turn = cx.listener(|pane: &mut Self, _: &ClickEvent, _, cx| {
            pane.on = !pane.on;
            if pane.says_its_own {
                cx.haptic(Haptic::Done);
            }
            cx.notify();
        });
        let pick = cx.processor(|pane: &mut Self, picked: usize, _, cx| {
            pane.picked = picked;
            cx.notify();
        });
        let choices = ["near", "far"].map(|way| (way.into(), way.into()));
        let lift = cx.listener(|pane: &mut Self, _: &ClickEvent, _, cx| {
            if pane.holds {
                pane.held = true;
                cx.notify();
            }
        });
        let buys = cx.listener(|_, _: &ClickEvent, _, cx| send(cx.host(), cx));
        let twice = cx.listener(|_, _: &ClickEvent, _, cx| {
            send(cx.host(), cx);
            send(cx.host(), cx);
        });
        let keeps = cx.listener(|_, _: &ClickEvent, _, cx| send(cx.host().unfelt(), cx));
        let goes_past = cx.listener(|_, _: &ClickEvent, _, cx| {
            let host = cx.host().past(|refusal| refusal.code == "taken");
            send(host, cx);
        });
        let comes_to_nothing = cx.listener(|_, _: &ClickEvent, _, cx| {
            cx.host().failed();
            cx.host().failed();
        });
        let looks_first = cx.listener(|_, _: &ClickEvent, _, cx| {
            let read = cx.host().hosted();
            cx.spawn(async move |this, cx| {
                read.await;
                let _ = this.update(cx, |_, cx| cx.emit(Looked));
            })
            .detach();
        });
        let follows = cx.listener(|_, _: &ClickEvent, _, cx| {
            cx.follow::<HostSession>((), |_, _, cx| send(cx.host(), cx))
                .detach();
        });
        let sends = |id: &'static str| div().id(id).role(Role::Button).aria_label(id).focusable();
        div()
            .child(design::switch(
                "switch", "Sound", self.on, true, &ladder, &theme, turn,
            ))
            .child(design::segmented(
                "ways",
                "Way",
                &ladder,
                &theme,
                Some(self.picked),
                choices,
                move |picked, window, app| pick(picked, window, app),
            ))
            .child(sends("card").on_click(|_, _, _| {}).on_aux_click(lift))
            .child(sends("buy").on_click(buys))
            .child(sends("buy-two").on_click(twice))
            .child(sends("keep").on_click(keeps))
            .child(sends("past").on_click(goes_past))
            .child(sends("nothing").on_click(comes_to_nothing))
            .child(sends("look").on_click(looks_first))
            .child(sends("follow").on_click(follows))
    }
}

fn opened(touch: bool) -> (TestAppContext, crate::Entity<Pane>) {
    let mut cx = TestAppContext::new();
    cx.simulate_touch(touch);
    let pane = cx.open::<Pane>();
    (cx, pane)
}

fn felt(cx: &TestAppContext) -> Vec<Haptic> {
    cx.host().requests::<HostHaptic>()
}

fn refused(cx: &TestAppContext, code: &str) {
    cx.host().refuse::<NamedSubmit>(code, "no");
}

#[test]
fn a_switch_is_felt_as_it_turns_on_and_as_it_turns_off_unless_the_view_says_more() {
    let (mut cx, pane) = opened(true);
    cx.simulate_click("switch");
    cx.simulate_click("switch");
    assert_eq!(felt(&cx), [Haptic::Touch; 2]);
    cx.update(&pane, |pane, _, cx| {
        pane.says_its_own = true;
        cx.notify();
    });
    cx.simulate_click("switch");
    assert_eq!(felt(&cx), [Haptic::Touch, Haptic::Touch, Haptic::Done]);
}

#[test]
fn one_picked_of_several_is_felt_and_the_one_that_was_picked_already_is_not() {
    let (mut cx, _) = opened(true);
    cx.simulate_click("near");
    assert!(felt(&cx).is_empty());
    cx.simulate_click("far");
    assert_eq!(felt(&cx), [Haptic::Touch]);
}

#[test]
fn a_press_held_to_what_it_opens_is_felt_where_it_opens_something() {
    let (mut cx, pane) = opened(true);
    cx.simulate_aux_click("card");
    assert!(felt(&cx).is_empty());
    cx.update(&pane, |pane, _, cx| {
        pane.holds = true;
        cx.notify();
    });
    cx.simulate_aux_click("card");
    assert_eq!(felt(&cx), [Haptic::Catch]);
    cx.simulate_click("card");
    assert_eq!(felt(&cx), [Haptic::Catch]);
}

#[test]
fn a_pointer_feels_none_of_them() {
    let (mut cx, pane) = opened(false);
    cx.update(&pane, |pane, _, cx| {
        pane.holds = true;
        cx.notify();
    });
    cx.simulate_click("switch");
    cx.simulate_click("far");
    cx.simulate_aux_click("card");
    assert!(felt(&cx).is_empty());
}

#[test]
fn an_op_refused_is_felt_once_for_the_press_that_sent_it() {
    let (mut cx, _) = opened(true);
    refused(&cx, "unauthorized");
    cx.simulate_click("buy-two");
    cx.run_until_parked();
    assert_eq!(felt(&cx), [Haptic::Failed]);
    cx.simulate_click("buy");
    cx.run_until_parked();
    assert_eq!(felt(&cx), [Haptic::Failed; 2]);
    let call = |_: &Call| Submitted::Refused {
        frame: [0; 32],
        until: 0,
        refusal: Error::new("wrong_state", "sold out"),
    };
    cx.host()
        .handle::<NamedSubmit>(move |asked| Ok(call(&asked)));
    cx.simulate_click("buy");
    cx.run_until_parked();
    assert_eq!(felt(&cx), [Haptic::Failed; 3]);
}

#[test]
fn two_presses_on_their_way_at_once_are_each_felt_as_they_are_refused() {
    let (mut cx, _) = opened(true);
    cx.host().never::<NamedSubmit>();
    cx.simulate_click("buy");
    cx.simulate_click("buy-two");
    cx.run_until_parked();
    refused(&cx, "unauthorized");
    cx.host().answer_held::<NamedSubmit>();
    cx.run_until_parked();
    assert_eq!(felt(&cx), [Haptic::Failed; 2]);
}

#[test]
fn an_op_asked_once_the_press_has_read_and_told_something_is_still_that_presss() {
    let (mut cx, _) = opened(true);
    refused(&cx, "unauthorized");
    cx.simulate_click("look");
    cx.run_until_parked();
    assert_eq!(felt(&cx), [Haptic::Failed]);
}

#[test]
fn an_op_nobody_pressed_for_is_not_felt_whatever_was_pressed_before_it() {
    let (mut cx, pane) = opened(true);
    let sessions = cx.host().stream::<HostSession>();
    refused(&cx, "unauthorized");
    for press in ["card", "keep", "follow"] {
        cx.simulate_click(press);
        cx.run_until_parked();
        cx.update(&pane, |_, _, cx| send(cx.host(), cx));
        cx.run_until_parked();
    }
    let sent = cx.host().requests::<NamedSubmit>().len();
    sessions.send(Session::default());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NamedSubmit>().len(), sent + 1);
    assert!(felt(&cx).is_empty());
}

#[test]
fn a_refusal_the_view_goes_on_from_is_not_felt_and_any_other_is() {
    let (mut cx, _) = opened(true);
    refused(&cx, "taken");
    cx.simulate_click("past");
    cx.run_until_parked();
    assert!(felt(&cx).is_empty());
    refused(&cx, "unauthorized");
    cx.simulate_click("past");
    cx.run_until_parked();
    assert_eq!(felt(&cx), [Haptic::Failed]);
}

#[test]
fn what_an_op_that_ran_was_for_is_felt_to_fail_once_a_press() {
    let (mut cx, _) = opened(true);
    cx.simulate_click("nothing");
    assert_eq!(felt(&cx), [Haptic::Failed]);
}

#[test]
fn an_op_the_person_declined_or_that_may_have_left_did_not_fail() {
    for code in [refusal::CONSENT_REFUSED, refusal::NODE_FAILED] {
        let (mut cx, _) = opened(true);
        refused(&cx, code);
        cx.simulate_click("buy");
        cx.run_until_parked();
        assert!(felt(&cx).is_empty(), "{code}");
    }
}
