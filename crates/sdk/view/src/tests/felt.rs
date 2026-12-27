//! What the kit tells the hand for every view: a press that does something, and that it is seen held, a
//! press held to what it opens, and once a press an op that did not go.
use serde::{Deserialize, Serialize};

use crate::design;
use crate::host::Error;
use crate::methods::{
    Call, Capability, Haptic, HostHaptic, HostSession, NamedSubmit, Session, Submitted, refusal,
};
use crate::prelude::*;
use crate::testing::TestAppContext;
use crate::{CursorStyle, Div, Role, Stateful, View};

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
        let (theme, ladder) = (Theme::light(), window.ladder());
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
        let row = |id: &'static str| design::sidebar_row(id, false, &ladder, &theme);
        let pressed = |drawn: Stateful<Div>, id: &'static str, role: Role| {
            drawn
                .role(role)
                .aria_label(id)
                .focusable()
                .on_click(|_, _, _| {})
        };
        let opens = |id: &'static str| pressed(row(id), id, Role::Button);
        let says = |id: &'static str, role: Role| pressed(div().id(id), id, role);
        let tabs = div()
            .id("tabs")
            .role(Role::TabList)
            .child(
                says("there", Role::Tab)
                    .aria_selected(false)
                    .aria_position_in_set(2),
            )
            .child(says("here", Role::Tab).aria_selected(true));
        let words = crate::StyledText::new("read more");
        let held = vec![
            design::Presses::of("does").press(|_, _, _| {}),
            design::Presses::of("does-nothing").idle(),
            design::Presses::of("holds-nothing"),
        ];
        let stand = design::Stand::default();
        let (list, made) = design::options("list", "List", &stand, held, |_, _, _| {});
        let options = ["does", "does-nothing", "holds-nothing"].map(|id| div().id(id).child(id));
        let options = options.into_iter().enumerate();
        let list = list.children(options.map(|(at, drawn)| made.option(at, drawn, false)));
        let face = img("face.png")
            .id("face")
            .role(Role::Button)
            .aria_label("face")
            .focusable()
            .on_click(|_, _, _| {});
        let sized = fitted(says("fitted", Role::Button), |size, style| {
            style.max_h(size.height * 0.5)
        });
        let picture = img("boat.png")
            .id("fitted-picture")
            .role(Role::Button)
            .aria_label("boat")
            .focusable()
            .on_click(|_, _, _| {});
        let picture = fitted(picture, |size, style| style.max_h(size.height * 0.5));
        let drawing = svg()
            .path("icons/x.svg")
            .id("fitted-drawing")
            .role(Role::Button)
            .aria_label("close")
            .focusable()
            .on_click(|_, _, _| {});
        let drawing = fitted(drawing, |size, style| style.max_h(size.height * 0.5));
        let link =
            crate::InteractiveText::new("words", words).on_click(vec![0..4, 5..9], |_, _, _| {});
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
            .child(opens("row"))
            .child(opens("lit").active(|row| row.opacity(0.9)))
            .child(row("still"))
            .child(link)
            .child(tabs)
            .child(says("slid", Role::Button).pans(crate::wire::Pans::Right))
            .child(says("message", Role::Article))
            .child(says("typed", Role::Button).cursor_text())
            .child(face)
            .child(sized)
            .child(picture)
            .child(drawing)
            .child(list)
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

const DID_NOT_GO: [Haptic; 2] = [Haptic::Touch, Haptic::Failed];

fn refused(cx: &TestAppContext, code: &str) {
    cx.host().refuse::<NamedSubmit>(code, "no");
}

#[test]
fn a_press_is_felt_once_whatever_it_does_and_what_takes_none_is_not() {
    let (mut cx, _) = opened(true);
    for (press, nth) in ["card", "row", "there", "here"].into_iter().zip(1..) {
        cx.simulate_click(press);
        assert_eq!(felt(&cx), vec![Haptic::Touch; nth], "{press}");
    }
    cx.simulate_rich_click("words", 0);
    assert_eq!(felt(&cx), [Haptic::Touch; 5]);
    for press in ["slid", "message"] {
        cx.simulate_click(press);
        assert_eq!(felt(&cx).len(), 5, "{press}");
    }
}

#[test]
fn a_pointer_is_a_hand_over_every_press_that_is_answered_and_over_nothing_else() {
    let (mut cx, _) = opened(false);
    let over = |cx: &TestAppContext, key: &str| {
        let style = cx.node(key).style()?;
        cx.styles()[style].mouse_cursor
    };
    let answered = [
        "card",
        "row",
        "there",
        "here",
        "far",
        "face",
        "does",
        "fitted",
        "fitted-picture",
        "fitted-drawing",
    ];
    let unanswered = ["still", "slid", "message"];
    for key in answered {
        assert_eq!(over(&cx, key), Some(CursorStyle::PointingHand), "{key}");
    }
    for key in unanswered {
        assert_eq!(over(&cx, key), None, "{key}");
    }
    for key in ["does-nothing", "holds-nothing"] {
        assert_eq!(over(&cx, key), Some(CursorStyle::Arrow), "{key}");
    }
    assert_eq!(over(&cx, "typed"), Some(CursorStyle::IBeam));
    cx.simulate_touch(true);
    for key in answered {
        assert_eq!(over(&cx, key), None, "{key}, under a finger");
    }
}

#[test]
fn a_pointer_is_no_hand_over_what_says_it_is_off() {
    let over = |is_off: bool| {
        let button = div()
            .id("send")
            .role(Role::Button)
            .aria_label("send")
            .aria_disabled(is_off)
            .on_click(|_, _, _| {});
        let (drawn, styles, _) = crate::testing::lower(|_: &mut Context<()>| button);
        styles[drawn.style()?].mouse_cursor
    };
    assert_eq!(over(false), Some(CursorStyle::PointingHand));
    assert_eq!(over(true), None);
}

#[test]
fn a_row_is_seen_held_under_a_finger_unless_it_says_how_itself() {
    let (mut cx, _) = opened(true);
    let held = |cx: &TestAppContext, key: &str| {
        let active = cx.interactivity(key).active?;
        cx.styles()[active].opacity
    };
    assert_eq!(held(&cx, "row"), Some(0.6));
    assert_eq!(held(&cx, "lit"), Some(0.9));
    assert_eq!(held(&cx, "still"), None, "it takes no press");
    cx.simulate_touch(false);
    assert_eq!(held(&cx, "row"), None);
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
fn one_of_several_is_felt_as_it_is_picked_and_as_it_is_pressed_again() {
    let (mut cx, _) = opened(true);
    cx.simulate_click("far");
    assert_eq!(felt(&cx), [Haptic::Touch]);
    cx.simulate_click("far");
    assert_eq!(felt(&cx), [Haptic::Touch; 2]);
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
    assert_eq!(felt(&cx), [Haptic::Catch, Haptic::Touch]);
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
    cx.simulate_click("row");
    cx.simulate_rich_click("words", 0);
    cx.simulate_aux_click("card");
    assert!(felt(&cx).is_empty());
}

#[test]
fn an_op_refused_is_felt_once_for_the_press_that_sent_it() {
    let (mut cx, _) = opened(true);
    refused(&cx, "unauthorized");
    cx.simulate_click("buy-two");
    cx.run_until_parked();
    assert_eq!(felt(&cx), DID_NOT_GO);
    cx.simulate_click("buy");
    cx.run_until_parked();
    assert_eq!(felt(&cx), DID_NOT_GO.repeat(2));
    let call = |_: &Call| Submitted::Refused {
        frame: [0; 32],
        until: 0,
        refusal: Error::new("wrong_state", "sold out"),
    };
    cx.host()
        .handle::<NamedSubmit>(move |asked| Ok(call(&asked)));
    cx.simulate_click("buy");
    cx.run_until_parked();
    assert_eq!(felt(&cx), DID_NOT_GO.repeat(3));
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
    assert_eq!(
        felt(&cx),
        [[Haptic::Touch; 2], [Haptic::Failed; 2]].concat()
    );
}

#[test]
fn an_op_asked_once_the_press_has_read_and_told_something_is_still_that_presss() {
    let (mut cx, _) = opened(true);
    refused(&cx, "unauthorized");
    cx.simulate_click("look");
    cx.run_until_parked();
    assert_eq!(felt(&cx), DID_NOT_GO);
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
    assert_eq!(felt(&cx), [Haptic::Touch; 3], "the presses alone");
}

#[test]
fn a_refusal_the_view_goes_on_from_is_not_felt_and_any_other_is() {
    let (mut cx, _) = opened(true);
    refused(&cx, "taken");
    cx.simulate_click("past");
    cx.run_until_parked();
    assert_eq!(felt(&cx), [Haptic::Touch]);
    refused(&cx, "unauthorized");
    cx.simulate_click("past");
    cx.run_until_parked();
    assert_eq!(felt(&cx), [Haptic::Touch, Haptic::Touch, Haptic::Failed]);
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
        assert_eq!(felt(&cx), [Haptic::Touch], "{code}");
    }
}
