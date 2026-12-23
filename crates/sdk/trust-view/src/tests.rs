//! Each dialog from the press that opens it to the op it sends, on a view that holds the slot.
use identity_contract::Op as Moderate;
use view::methods::{Submit, Submitted};
use view::testing::TestAppContext;

use super::*;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Screen {
    #[serde(skip)]
    trust: Trust,
}

impl View for Screen {
    const NAME: &'static str = "Screen";
    const CAPABILITIES: &'static [Capability] = &[Capability::Op, Capability::Host];
}

fn trust(screen: &mut Screen) -> &mut Trust {
    &mut screen.trust
}

fn mina() -> Someone {
    Someone {
        account: 41,
        name: "Mina".into(),
    }
}

fn message() -> About {
    About::Message(Message {
        resource: account(9),
        seq: 3,
        author: "Mina".into(),
        text: "Followers for sale".into(),
        sealed: false,
        by: Some(mina()),
    })
}

const PRESSES: [&str; 4] = ["report", "report-account", "block", "suspend"];

fn asked(press: &str) -> Asking {
    match press {
        "report" => Asking::Report(message()),
        "report-account" => Asking::Report(About::Account(mina())),
        "block" => Asking::Block(mina()),
        _ => Asking::Suspend(mina()),
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(window.touch());
        let buttons = PRESSES.map(|press| {
            let open = cx.listener(move |screen: &mut Screen, _: &ClickEvent, window, cx| {
                ask(screen, trust, asked(press), window, cx);
            });
            design::button(press, press, &ladder, &theme, open)
        });
        let screen = div().id("screen").size_full().children(buttons);
        over(
            &self.trust,
            screen,
            ("duckpond#0a1b", false),
            trust,
            cx,
            &ladder,
            &theme,
        )
    }
}

fn opened(touch: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.set_global(Theme::light());
    let applied = || Submitted::Applied {
        frame: [0; 32],
        until: 1,
        output: Vec::new(),
    };
    cx.host()
        .handle::<Submit<Conversations>>(move |_| Ok(applied()));
    cx.host().handle::<Submit<Identity>>(move |_| Ok(applied()));
    cx.open::<Screen>();
    cx.simulate_touch(touch);
    cx.run_until_parked();
    cx
}

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

#[test]
fn a_reported_message_carries_the_note_and_then_offers_to_block_who_wrote_it() {
    for touch in [false, true] {
        let mut cx = opened(touch);
        press(&mut cx, "report");
        assert!(cx.has_text("Report this message"));
        assert!(cx.has_text("Followers for sale"));
        assert!(cx.has_text(&words::who_sees_a_message("duckpond")));
        cx.simulate_input(NOTE, " Spam, third time today. ");
        press(&mut cx, CONFIRM);
        let sent = cx.host().requests::<Submit<Conversations>>();
        let note = Some("Spam, third time today.".to_owned());
        assert_eq!(
            sent,
            [conversations_contract::Op::Report {
                resource: account(9),
                seq: Some(3),
                note,
            }]
        );
        assert!(cx.has_text("Report sent"));
        press(&mut cx, "trust-sent-block");
        assert!(cx.has_text("Block Mina?"));
        press(&mut cx, CONFIRM);
        let blocked = cx.host().requests::<Submit<Identity>>();
        let block = Moderate::Block {
            account: 41,
            blocked: true,
        };
        assert_eq!(blocked, [block]);
        assert!(cx.find("trust-dialog").is_none());
    }
}

#[test]
fn an_account_is_reported_as_itself_and_with_no_note_when_none_is_typed() {
    let mut cx = opened(false);
    press(&mut cx, "report-account");
    assert!(cx.has_text("Report Mina"));
    press(&mut cx, CONFIRM);
    let sent = cx.host().requests::<Submit<Conversations>>();
    let report = conversations_contract::Op::Report {
        resource: account(41),
        seq: None,
        note: None,
    };
    assert_eq!(sent, [report]);
    press(&mut cx, CONFIRM);
    assert!(cx.find("trust-dialog").is_none());
}

#[test]
fn a_refused_op_says_why_and_keeps_what_was_typed() {
    let mut cx = opened(false);
    cx.host()
        .refuse::<Submit<Conversations>>("unauthorized", "one of its readers reports it");
    press(&mut cx, "report");
    cx.simulate_input(NOTE, "Spam");
    press(&mut cx, CONFIRM);
    assert!(cx.find("trust-refused").is_some());
    assert_eq!(cx.field_text(NOTE).as_deref(), Some("Spam"));
    press(&mut cx, CANCEL);
    assert!(cx.find("trust-dialog").is_none());
    press(&mut cx, "suspend");
    assert!(cx.has_text("Suspend Mina?"));
    assert!(cx.find("trust-refused").is_none());
    press(&mut cx, CONFIRM);
    let sent = cx.host().requests::<Submit<Identity>>();
    assert_eq!(sent, [Moderate::Suspend { account: 41 }]);
}

#[test]
fn a_dismissed_dialog_sends_nothing() {
    for asks in PRESSES {
        let mut cx = opened(true);
        press(&mut cx, asks);
        cx.simulate_dismiss("trust-overlay");
        cx.run_until_parked();
        assert!(cx.find("trust-dialog").is_none());
        assert!(cx.host().requests::<Submit<Identity>>().is_empty());
        assert!(cx.host().requests::<Submit<Conversations>>().is_empty());
    }
}

#[test]
fn an_act_under_way_keeps_its_dialog_until_it_is_answered() {
    let mut cx = opened(false);
    cx.host().never::<Submit<Identity>>();
    press(&mut cx, "block");
    press(&mut cx, CONFIRM);
    cx.simulate_dismiss("trust-overlay");
    cx.run_until_parked();
    assert!(cx.find("trust-dialog").is_some());
}
