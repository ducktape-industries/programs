//! Reporting a message and blocking who wrote it, from the message's own menu to the op it sends.
use super::reports::operating;
use super::*;
use view::methods::LinkPlace;

const REPORT: &str = "chat-menu-report";
const BLOCK: &str = "chat-menu-block";

fn menu_of(cx: &mut TestAppContext, message: &str) {
    let event = view::MouseDownEvent {
        button: view::MouseButton::Right,
        position: view::Point {
            x: view::px(700.),
            y: view::px(300.),
        },
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    };
    cx.simulate_mouse_down(&format!("chat-message-{message}-row"), event);
    cx.run_until_parked();
}

#[test]
fn someone_elses_message_is_reported_with_a_note_and_its_author_can_then_be_blocked() {
    let (mut cx, _view, _) = opened();
    cx.host()
        .handle::<Submit<::conversations::Conversations>>(|_| {
            Ok(view::testing::applied(Vec::new()))
        });
    menu_of(&mut cx, "m2");
    cx.simulate_click(REPORT);
    cx.run_until_parked();
    assert!(cx.has_text("hi there"), "{:?}", cx.texts());
    cx.simulate_input("trust-note", "Threatens me");
    cx.simulate_click("trust-confirm");
    cx.run_until_parked();
    let sent = ::conversations::Op::Report {
        resource: a_page(),
        seq: Some(2),
        note: Some("Threatens me".into()),
    };
    let asked = cx
        .host()
        .requests::<Submit<::conversations::Conversations>>();
    assert_eq!(asked, [sent]);
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_click("trust-sent-block");
    cx.run_until_parked();
    cx.simulate_click("trust-confirm");
    cx.run_until_parked();
    let blocked = cx.host().requests::<Submit<Identity>>();
    assert!(
        matches!(
            blocked.as_slice(),
            [identity::Op::Block {
                account: 8,
                blocked: true
            }]
        ),
        "{blocked:?}"
    );
}

#[test]
fn blocking_from_the_menu_asks_first() {
    let (mut cx, _view, _) = opened();
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    menu_of(&mut cx, "m2");
    cx.simulate_click(BLOCK);
    cx.run_until_parked();
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());
    cx.simulate_click("trust-confirm");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Identity>>().len(), 1);
    assert!(cx.find("trust-dialog").is_none());
}

#[test]
fn ones_own_message_and_a_deleted_one_offer_neither() {
    let talk = Talk::new();
    talk.rows.borrow_mut().push(MsgRow {
        deleted: true,
        ..row(4, 8, "")
    });
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(4),
        ..row(5, 7, "why was it deleted?")
    });
    let (mut cx, _view, _) = open_on(talk, |_| {});
    for message in ["m1", "m4"] {
        menu_of(&mut cx, message);
        assert!(cx.find(REPORT).is_none(), "{message}");
        assert!(cx.find(BLOCK).is_none(), "{message}");
    }
}

#[test]
fn a_link_that_reports_an_account_asks_sends_and_opens_the_account_again() {
    for touch in [false, true] {
        let (mut cx, _view, _) = operating("report-account/8", touch, Vec::new());
        cx.host()
            .handle::<Submit<::conversations::Conversations>>(|_| {
                Ok(view::testing::applied(Vec::new()))
            });
        assert!(cx.has_text("Report ada"), "{:?}", cx.texts());
        cx.simulate_input("trust-note", "Sells followers");
        cx.simulate_click("trust-confirm");
        cx.run_until_parked();
        let sent = cx
            .host()
            .requests::<Submit<::conversations::Conversations>>();
        let report = ::conversations::Op::Report {
            resource: trust_view::account("identity", 8),
            seq: None,
            note: Some("Sells followers".into()),
        };
        assert_eq!(sent, [report]);
        assert!(cx.host().visited(LinkPlace::Here).is_empty());
        cx.simulate_click("trust-confirm");
        cx.run_until_parked();
        assert!(cx.find("trust-dialog").is_none());
        let opened = cx.host().visited(LinkPlace::Here);
        assert!(opened[0].ends_with("/identity/8"), "{opened:?}");
    }
}

#[test]
fn another_link_puts_the_report_of_an_account_away() {
    let (mut cx, _view, _) = operating("report-account/8", false, Vec::new());
    assert!(cx.find("trust-dialog").is_some());
    cx.host().stream::<HostRoute>().send("reports".into());
    cx.run_until_parked();
    assert!(cx.find("trust-dialog").is_none());
    assert!(cx.host().visited(LinkPlace::Here).is_empty());
}
