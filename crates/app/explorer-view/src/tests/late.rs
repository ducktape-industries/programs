//! What answers after the reader has moved on: it lands on the page, the form or the reader that
//! asked, or on nothing.
use super::access::{seated, session_of, waiting};
use super::*;
use view::methods::Submit;

const LOCKED: &str = "Unlock a key first.";

fn locked() -> Error {
    Error {
        code: view::methods::refusal::SESSION_LOCKED.into(),
        message: LOCKED.into(),
    }
}

#[test]
fn a_hash_found_late_leaves_the_reader_on_the_page_opened_since() {
    let (mut cx, _) = ready();
    cx.host().never::<ChainBlock>();
    cx.simulate_input("explorer-search", &abi::hex(&[0xee; 32]));
    cx.simulate_submit("explorer-search");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ChainBlock>().len(), 1);
    cx.simulate_click("explorer-tab-accounts");
    cx.run_until_parked();
    cx.host().handle::<ChainBlock>(|_| Ok(chain(12).pop()));
    cx.host().answer_held::<ChainBlock>();
    cx.run_until_parked();
    assert!(
        cx.find("explorer-accounts-list").is_some() && cx.find("explorer-block").is_none(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_block_that_leaves_the_window_stays_on_its_page() {
    let mut cx = TestAppContext::new();
    let heads = cx.host().stream::<ChainHeads>();
    let tip = Rc::new(RefCell::new(12));
    node(&mut cx, tip.clone());
    cx.open::<Explorer>();
    cx.run_until_parked();
    cx.simulate_click("explorer-block-12");
    cx.run_until_parked();
    *tip.borrow_mut() = 5_000;
    heads.send(Head {
        height: 5_000,
        time: T0 + 5_000_000,
        id: [4; 32],
    });
    cx.run_until_parked();
    assert!(
        cx.has_text(&abi::hex(&[112; 32])) && cx.find("explorer-block-loading").is_none(),
        "{:?}",
        cx.texts()
    );
}

fn removing_chat() -> (TestAppContext, view::testing::StreamSender<HostSession>) {
    let (mut cx, session) = seated(Some(3), ADA, false, waiting(), Vec::new(), 1000);
    cx.host().never::<Submit<Programs>>();
    cx.simulate_click("explorer-remove-chat");
    cx.run_until_parked();
    cx.simulate_click("explorer-form-submit");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    (cx, session)
}

#[test]
fn a_refusal_of_a_closed_forms_op_is_not_said_on_the_form_opened_since() {
    let (mut cx, _session) = removing_chat();
    cx.simulate_click("explorer-form-close");
    cx.run_until_parked();
    cx.simulate_click("explorer-upgrade-chat");
    cx.run_until_parked();
    cx.host().handle::<Submit<Programs>>(|_| Err(locked()));
    cx.host().answer_held::<Submit<Programs>>();
    cx.run_until_parked();
    assert!(cx.find("explorer-form").is_some(), "{:?}", cx.texts());
    assert!(
        cx.find("explorer-form-problem").is_none() && cx.find("explorer-note").is_some(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn only_the_form_that_sent_a_change_is_busy_with_it() {
    let (mut cx, _session) = removing_chat();
    let stands = |cx: &mut TestAppContext| {
        [false, true].map(|touch| {
            cx.simulate_touch(touch);
            cx.run_until_parked();
            let submit = &cx.interactivity("explorer-form-submit").aria;
            (submit.disabled, submit.busy)
        })
    };
    assert!(stands(&mut cx).iter().all(|(_, is_busy)| *is_busy));
    cx.simulate_touch(false);
    cx.run_until_parked();
    cx.simulate_click("explorer-form-close");
    cx.run_until_parked();
    cx.simulate_click("explorer-upgrade-chat");
    cx.run_until_parked();
    assert_eq!(stands(&mut cx), [(Some(true), false); 2]);
}

#[test]
fn a_form_waits_for_its_account_to_be_told_again() {
    let (mut cx, session) = removing_chat();
    session.send(session_of(None, ADA));
    cx.run_until_parked();
    session.send(session_of(Some(3), ADA));
    cx.run_until_parked();
    assert!(cx.find("explorer-form").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_change_that_is_out_stays_the_only_one_when_someone_else_signs_in() {
    let (mut cx, session) = removing_chat();
    session.send(session_of(Some(5), STRANGER));
    cx.run_until_parked();
    assert!(cx.find("explorer-form").is_none(), "{:?}", cx.texts());
    cx.simulate_click("explorer-remove-explorer");
    cx.run_until_parked();
    assert!(
        cx.interactivity("explorer-form-submit").on_click.is_none(),
        "the first change is still out"
    );
}
