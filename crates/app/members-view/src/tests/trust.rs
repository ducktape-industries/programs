//! What a profile offers about someone else, from the press to the op it sends, on the desk and
//! on a phone.
use super::*;
use identity::{Op, Reply, Standing};
use std::cell::RefCell;
use std::rc::Rc;
use view::methods::Submit;

#[derive(Default)]
struct Stands {
    blocked: bool,
    operates: bool,
    suspended: bool,
}

fn answers(cx: &mut TestAppContext, stands: Stands) -> Rc<RefCell<Stands>> {
    let stands = Rc::new(RefCell::new(stands));
    let read = stands.clone();
    cx.host().handle::<Query<Identity>>(move |query| {
        let stands = read.borrow();
        Ok(match &query {
            identity::Query::Blocks { pairs } => {
                assert!(
                    pairs.iter().all(|(by, _)| *by == 7),
                    "the reader's own blocks"
                );
                Reply::Blocks(vec![stands.blocked; pairs.len()])
            }
            identity::Query::Operates { account: 7 } => Reply::Operates(stands.operates),
            identity::Query::Standings { .. } => {
                Reply::Standings(vec![Some(match stands.suspended {
                    true => Standing::Suspended,
                    false => Standing::Active,
                })])
            }
            _ => knows(everyone())(query.clone())?,
        })
    });
    let write = stands.clone();
    cx.host().handle::<Submit<Identity>>(move |op| {
        let mut stands = write.borrow_mut();
        match op {
            Op::Block {
                account: 11,
                blocked,
            } => stands.blocked = blocked,
            Op::Suspend { account: 11 } => stands.suspended = true,
            Op::Resume { account: 11 } => stands.suspended = false,
            other => panic!("unexpected op {other:?}"),
        }
        Ok(view::testing::applied(Vec::new()))
    });
    stands
}

fn shown(touch: bool, stands: Stands) -> (TestAppContext, Rc<RefCell<Stands>>) {
    let mut cx = TestAppContext::new();
    respond(&mut cx);
    cx.host()
        .runs(&[chat::PROGRAM, conversations_contract::PROGRAM]);
    let stands = answers(&mut cx, stands);
    reads_ada(&mut cx, touch);
    (cx, stands)
}

fn reads_ada(cx: &mut TestAppContext, touch: bool) {
    cx.open::<Members>();
    cx.simulate_touch(touch);
    cx.host().stream::<HostSession>().send(Session {
        account: Some(7),
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.host().stream::<HostRoute>().send("11".into());
    cx.run_until_parked();
}

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
}

#[test]
fn a_block_shows_what_it_does_takes_open_dm_away_and_lets_go() {
    for touch in [false, true] {
        let (mut cx, stands) = shown(touch, Stands::default());
        assert!(cx.find("members-open-dm").is_some());
        assert!(
            cx.find("members-suspend").is_none(),
            "the reader runs nothing"
        );
        press(&mut cx, "members-block");
        assert!(cx.has_text("Block ada?"));
        press(&mut cx, "trust-confirm");
        assert!(stands.borrow().blocked);
        assert!(cx.find("members-blocked").is_some());
        assert!(cx.find("members-open-dm").is_none());
        assert!(cx.has_text(&trust_view::words::blocked("ada")));
        press(&mut cx, "members-unblock");
        assert!(!stands.borrow().blocked);
        assert!(cx.find("members-blocked").is_none());
        assert!(cx.find("members-open-dm").is_some());
    }
}

#[test]
fn whoever_runs_the_network_suspends_a_person_and_resumes_them() {
    for touch in [false, true] {
        let runs = Stands {
            operates: true,
            ..Stands::default()
        };
        let (mut cx, stands) = shown(touch, runs);
        press(&mut cx, "members-suspend");
        assert!(cx.has_text("Suspend ada?"));
        press(&mut cx, "trust-confirm");
        assert!(stands.borrow().suspended);
        assert!(cx.find("members-suspended").is_some());
        assert!(cx.has_text(&trust_view::words::suspended("ada", "testnet")));
        press(&mut cx, "members-resume");
        assert!(!stands.borrow().suspended);
        assert!(cx.find("members-suspended").is_none());
    }
}

#[test]
fn an_account_is_reported_only_where_conversations_runs() {
    let (mut cx, _) = shown(false, Stands::default());
    cx.host()
        .handle::<Submit<conversations_contract::Contract>>(|_| {
            Ok(view::testing::applied(Vec::new()))
        });
    press(&mut cx, "members-report");
    assert!(cx.has_text("Report ada"));
    press(&mut cx, "trust-confirm");
    let sent = cx
        .host()
        .requests::<Submit<conversations_contract::Contract>>();
    let report = conversations_contract::Op::Report {
        resource: trust_view::account(11),
        seq: None,
        note: None,
    };
    assert_eq!(sent, [report]);

    let (mut cx, _) = ready();
    cx.simulate_click("members-row-11");
    cx.run_until_parked();
    assert!(cx.find("members-block").is_some());
    assert!(cx.find("members-report").is_none());
}

#[test]
fn what_the_reader_may_do_comes_at_once_and_beside_the_buttons_that_stand() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        respond(&mut cx);
        cx.host()
            .runs(&[chat::PROGRAM, conversations_contract::PROGRAM]);
        cx.host()
            .handle_or_hold::<Query<Identity>>(|query| match query {
                identity::Query::Blocks { .. } => Some(Ok(Reply::Blocks(vec![false]))),
                identity::Query::Operates { .. } => None,
                _ => Some(knows(everyone())(query)),
            });
        reads_ada(&mut cx, touch);
        assert!(cx.find("members-explorer").is_some());
        for verb in ["members-report", "members-block"] {
            assert!(cx.find(verb).is_none(), "{verb}, touch {touch}");
        }
        answers(&mut cx, Stands::default());
        cx.host().answer_held::<Query<Identity>>();
        cx.run_until_parked();
        let mut order = ["Report", "Block", "Open DM", "Explorer"];
        if touch {
            order.rotate_left(2);
        }
        let texts = cx.texts();
        let places = order.map(|label| texts.iter().position(|text| text == label).unwrap());
        assert!(places.is_sorted(), "touch {touch}: {places:?}");
    }
}

#[test]
fn the_reader_and_a_program_are_offered_nothing() {
    for route in ["7", "8"] {
        let (mut cx, _) = shown(false, Stands::default());
        cx.host().stream::<HostRoute>().send(route.into());
        cx.run_until_parked();
        for verb in ["members-report", "members-block", "members-suspend"] {
            assert!(cx.find(verb).is_none(), "{verb} on {route}");
        }
    }
}

#[test]
fn back_lets_go_of_a_dialog_before_the_page() {
    let (mut cx, _) = shown(true, Stands::default());
    press(&mut cx, "members-block");
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("trust-dialog").is_none());
    assert!(cx.find("members-member").is_some());
}

#[test]
fn an_unblock_refused_after_another_account_is_shown_is_told_on_the_page_it_was_for() {
    let blocked = Stands {
        blocked: true,
        ..Stands::default()
    };
    let (mut cx, _) = shown(false, blocked);
    cx.host().never::<Submit<Identity>>();
    cx.simulate_click("members-unblock");
    cx.host().stream::<HostRoute>().send("9".into());
    cx.run_until_parked();
    cx.host()
        .refuse::<Submit<Identity>>("unauthorized", "Not yours to unblock");
    cx.host().answer_held::<Submit<Identity>>();
    cx.run_until_parked();
    assert!(cx.find("members-trust-refused").is_none());
    cx.host().stream::<HostRoute>().send("11".into());
    cx.run_until_parked();
    assert!(cx.find("members-trust-refused").is_some());
}
