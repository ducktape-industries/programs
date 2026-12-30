//! Each dialog from the press that opens it to the op it sends and how that ended, on a view that
//! shows one account at a time.
use conversations_contract::{Contract as Talks, Op as Says};
use identity_role::{Contract as Identity, Op as Moderate};
use view::methods::{ChainHeads, ChainTx, Head, NamedChanges, Submit, Submitted, refusal};
use view::testing::TestAppContext;
use view::wire::Node;

use super::*;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Screen {
    #[serde(skip)]
    trust: Option<Entity<Trust>>,
    #[serde(skip)]
    shown: u64,
}

impl View for Screen {
    const NAME: &'static str = "Screen";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.trust = Some(cx.new(|_| Trust::reporting_by(says)));
        self.shown = MINA;
    }
}

fn says(
    host: Host,
    resource: Resource,
    seq: Option<u64>,
    note: Option<String>,
) -> Pin<Box<dyn Future<Output = Ended>>> {
    Box::pin(async move {
        let report = Says::Report {
            resource,
            seq,
            note,
        };
        let answer = host.ask::<Submit<Talks>>(report).await;
        host.ended(conversations_contract::PROGRAM, answer).await
    })
}

const MINA: u64 = 41;
const OTTO: u64 = 42;

impl Screen {
    fn show(&mut self, account: u64, cx: &mut Context<Self>) {
        self.shown = account;
        self.trust.as_ref().unwrap().update(cx, Trust::leave);
        cx.notify();
    }
}

fn mina() -> Someone {
    Someone {
        account: MINA,
        name: "Mina".into(),
    }
}

fn message() -> About {
    About::Message(Message {
        resource: account("identity", 9),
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
        let ladder = window.ladder();
        let trust = self.trust.as_ref().unwrap();
        let buttons = PRESSES.map(|press| {
            let on = trust.clone();
            let open = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                on.update(cx, |trust, cx| trust.ask(asked(press), window, cx));
            };
            design::button(press, press, &ladder, &theme, open)
        });
        let show = [("mina", MINA), ("otto", OTTO)].map(|(name, account)| {
            let show = cx.listener(move |screen: &mut Screen, _: &ClickEvent, _, cx| {
                screen.show(account, cx);
            });
            design::button(name, name, &ladder, &theme, show)
        });
        let (on, shown) = (trust.clone(), self.shown);
        let unblock = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            on.update(cx, |trust, cx| trust.unblock(shown, cx));
        };
        let unblock = design::button("unblock", "unblock", &ladder, &theme, unblock);
        let problem = trust.get().problem(shown).map(str::to_owned);
        let problem = problem.map(|problem| div().id("problem").child(problem));
        let screen = div()
            .id("screen")
            .size_full()
            .children(buttons)
            .children(show)
            .child(unblock)
            .children(problem)
            .children(told(trust, cx));
        over(trust, screen, ("duckpond#0a1b", false), &ladder, &theme, cx)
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
    cx.host().handle::<Submit<Talks>>(move |_| Ok(applied()));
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
        let sent = cx.host().requests::<Submit<Talks>>();
        let note = Some("Spam, third time today.".to_owned());
        assert_eq!(
            sent,
            [Says::Report {
                resource: account("identity", 9),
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
            account: MINA,
            blocked: true,
        };
        assert_eq!(blocked, [block]);
        assert!(cx.find("trust-dialog").is_none());
    }
}

fn told_at<'a>(cx: &'a TestAppContext, place: &str) -> Option<&'a str> {
    let told = cx.find(place)?.children().first()?;
    told.interactivity()?.aria.label.as_deref()
}

#[test]
fn what_an_act_did_is_told_once_in_the_dialog_that_stands_or_in_the_views_root() {
    let mut cx = opened(false);
    press(&mut cx, "report-account");
    press(&mut cx, CONFIRM);
    assert_eq!(told_at(&cx, "trust-told-over"), Some("Report sent"));
    press(&mut cx, CONFIRM);
    assert_eq!(told_at(&cx, "trust-told"), None, "the dialog told it");
    press(&mut cx, "block");
    press(&mut cx, CONFIRM);
    assert_eq!(told_at(&cx, "trust-told"), Some("Blocked Mina"));
    press(&mut cx, "unblock");
    assert_eq!(told_at(&cx, "trust-told"), Some("Unblocked"));
}

#[test]
fn an_account_is_reported_as_itself_and_with_no_note_when_none_is_typed() {
    let mut cx = opened(false);
    press(&mut cx, "report-account");
    assert!(cx.has_text("Report Mina"));
    press(&mut cx, CONFIRM);
    let sent = cx.host().requests::<Submit<Talks>>();
    let report = Says::Report {
        resource: account("identity", MINA),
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
        .refuse::<Submit<Talks>>("unauthorized", "one of its readers reports it");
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
    assert_eq!(
        sent,
        [Moderate::Pause {
            account: MINA,
            paused: true,
        }]
    );
}

#[test]
fn what_a_person_turns_down_on_the_apps_card_leaves_the_dialog_as_it_stood() {
    for asks in PRESSES {
        let mut cx = opened(false);
        let no = "the person did not confirm";
        cx.host()
            .refuse::<Submit<Identity>>(refusal::CONSENT_REFUSED, no);
        cx.host()
            .refuse::<Submit<Talks>>(refusal::CONSENT_REFUSED, no);
        press(&mut cx, asks);
        let stood = cx.texts();
        press(&mut cx, CONFIRM);
        assert_eq!(cx.texts(), stood);
        assert!(cx.find("trust-dialog").is_some());
        assert!(cx.find("trust-refused").is_none());
        assert_ne!(cx.interactivity(CONFIRM).aria.disabled, Some(true));
        press(&mut cx, CANCEL);
        assert!(cx.find("problem").is_none());
    }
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
        assert!(cx.host().requests::<Submit<Talks>>().is_empty());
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

fn refuses(cx: &TestAppContext) {
    cx.host()
        .refuse::<Submit<Identity>>("unauthorized", "a block is its maker's to undo");
}

fn unblocks(cx: &TestAppContext) -> Vec<u64> {
    let sent = cx.host().requests::<Submit<Identity>>().into_iter();
    let whom = sent.map(|op| match op {
        Moderate::Block { account, .. } => account,
        other => panic!("{other:?}"),
    });
    whom.collect()
}

#[test]
fn an_unblock_refused_after_another_account_is_shown_is_told_of_the_one_it_was_for() {
    let mut cx = opened(false);
    cx.host().never::<Submit<Identity>>();
    press(&mut cx, "unblock");
    press(&mut cx, "otto");
    refuses(&cx);
    cx.host().answer_held::<Submit<Identity>>();
    cx.run_until_parked();
    assert!(cx.find("problem").is_none(), "{:?}", cx.texts());
    press(&mut cx, "mina");
    assert!(cx.find("problem").is_some(), "{:?}", cx.texts());
}

#[test]
fn an_act_under_way_about_one_account_holds_up_no_other() {
    let mut cx = opened(false);
    cx.host().never::<Submit<Identity>>();
    press(&mut cx, "unblock");
    press(&mut cx, "otto");
    press(&mut cx, "unblock");
    press(&mut cx, "unblock");
    assert_eq!(unblocks(&cx), [MINA, OTTO]);
}

#[test]
fn a_dialog_left_with_its_act_under_way_is_gone_and_its_refusal_is_told_there_later() {
    let mut cx = opened(false);
    cx.host().never::<Submit<Identity>>();
    press(&mut cx, "block");
    press(&mut cx, CONFIRM);
    cx.simulate_click("otto");
    cx.run_until_parked();
    assert!(cx.find("trust-dialog").is_none());
    refuses(&cx);
    cx.host().answer_held::<Submit<Identity>>();
    cx.run_until_parked();
    assert!(cx.find("problem").is_none() && cx.find("trust-dialog").is_none());
    press(&mut cx, "mina");
    assert!(cx.find("problem").is_some(), "{:?}", cx.texts());
    press(&mut cx, "block");
    assert!(cx.find("problem").is_none() && cx.find("trust-refused").is_none());
}

#[test]
fn an_act_in_doubt_is_under_way_until_a_block_tells() {
    let mut cx = opened(false);
    let heads = cx.host().stream::<ChainHeads>();
    let _wrote = cx.host().stream::<NamedChanges>();
    cx.host().handle::<ChainTx>(|_| Ok(None));
    cx.host().handle::<Submit<Identity>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [7; 32],
            until: 5,
        })
    });
    press(&mut cx, "block");
    press(&mut cx, CONFIRM);
    cx.simulate_dismiss("trust-overlay");
    cx.run_until_parked();
    assert!(cx.find("trust-dialog").is_some() && cx.find("trust-refused").is_none());
    heads.send(Head {
        height: 6,
        ..Head::default()
    });
    cx.run_until_parked();
    assert!(cx.find("trust-refused").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_dialogs_verbs_stay_inside_it_at_large_letters() {
    fn wraps_around(cx: &TestAppContext, node: &Node, key: &str) -> bool {
        let holds = |node: &Node| {
            let mut seen = vec![node];
            while let Some(node) = seen.pop() {
                if node.key() == Some(key) {
                    return true;
                }
                seen.extend(node.children());
            }
            false
        };
        let Some(within) = node.children().iter().find(|child| holds(child)) else {
            return false;
        };
        let wraps = (node.style()).is_some_and(|row| cx.styles()[row].flex_wrap.is_some());
        wraps || wraps_around(cx, within, key)
    }
    let mut cx = opened(true);
    cx.simulate_resize(125., 271.);
    press(&mut cx, "report");
    let dialog = cx.find("trust-dialog").expect("the dialog");
    assert!(
        [CANCEL, CONFIRM]
            .iter()
            .all(|verb| wraps_around(&cx, dialog, verb))
    );
}
