//! What a profile offers about someone else, from the press to the op it sends, on the desk and
//! on a phone.
use super::*;
use identity::{Op, Reply, Standing};
use std::cell::RefCell;
use std::rc::Rc;
use view::methods::{LinkPlace, Submit};

#[derive(Default)]
struct Stands {
    blocked: bool,
    operates: bool,
    suspended: bool,
}

fn answers(cx: &mut TestAppContext, stands: Stands) -> Rc<RefCell<Stands>> {
    let stands = Rc::new(RefCell::new(stands));
    owned::owned_by(cx, stands.borrow().operates);
    let read = stands.clone();
    let known = told(knows(everyone()), move |known| {
        let is_out = read.borrow().suspended && known.number == 11;
        if is_out {
            known.standing = Standing::Suspended;
        }
    });
    let read = stands.clone();
    cx.host()
        .handle::<Query<Identity>>(move |query| match &query {
            identity::Query::Refuses {
                pairs,
                why: Refusal::Blocked,
            } => {
                assert!(
                    pairs.iter().all(|(by, _)| *by == 7),
                    "the reader's own blocks"
                );
                Ok(Reply::Refuses(vec![read.borrow().blocked; pairs.len()]))
            }
            _ => known(query),
        });
    let write = stands.clone();
    cx.host().handle::<Submit<Identity>>(move |op| {
        let mut stands = write.borrow_mut();
        match op {
            Op::Block {
                account: 11,
                blocked,
            } => stands.blocked = blocked,
            Op::Pause {
                account: 11,
                paused,
            } => stands.suspended = paused,
            other => panic!("unexpected op {other:?}"),
        }
        Ok(view::testing::applied(Vec::new()))
    });
    stands
}

fn shown(touch: bool, stands: Stands) -> (TestAppContext, Rc<RefCell<Stands>>) {
    let mut cx = TestAppContext::new();
    respond(&mut cx);
    runs_rooms_and_what_is_said(&cx);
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
        let suspend = "members-suspend";
        if !touch {
            let style = cx.style(suspend);
            assert!(style.background.is_none() && style.border_color.is_none());
        }
        press(&mut cx, suspend);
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
fn an_account_is_reported_only_where_a_program_keeps_what_is_said() {
    for touch in [false, true] {
        let (mut cx, _) = shown(touch, Stands::default());
        cx.host().fills(messaging_trait::NAME, Some("acme/talks"));
        cx.run_until_parked();
        press(&mut cx, "members-report");
        let opened = cx.host().visited(LinkPlace::Here);
        let report = "duck://testnet-0a1b2c3d/@acme/talks/report-account/11";
        assert_eq!(opened, [report], "touch {touch}");
    }

    let (mut cx, _) = ready();
    cx.host().fills(messaging_trait::NAME, None);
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
        runs_rooms_and_what_is_said(&cx);
        cx.host()
            .handle_or_hold::<Query<Identity>>(|query| match query {
                identity::Query::Refuses { .. } => None,
                _ => Some(knows(everyone())(query)),
            });
        reads_ada(&mut cx, touch);
        assert!(cx.find("members-explorer").is_none());
        for verb in ["members-report", "members-block"] {
            assert!(cx.find(verb).is_none(), "{verb}, touch {touch}");
        }
        answers(&mut cx, Stands::default());
        cx.host().answer_held::<Query<Identity>>();
        cx.run_until_parked();
        let mut order = ["Report", "Block", "Open DM"];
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
