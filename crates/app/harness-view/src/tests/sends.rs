//! How a write ended is told of what was asked for, wherever the reader went while it was on its way.
use super::*;
use view::Ended;
use view::methods::refusal::{CONSENT_REFUSED, NOT_ASKED};
use view::methods::{Bulked, ChainTx, Located, NamedChanges, OpBulk, OpOut, Outcome, Receipt, Tx};

const NOT_YOURS: &str = "account 7 may not write here";

fn refusal() -> Error {
    Error::new(program::code::UNAUTHORIZED, NOT_YOURS)
}

fn said_of_it() -> String {
    design::ended(&Ended::Refused(refusal())).expect("a refusal is said")
}

fn sending_rover(cx: &mut TestAppContext) {
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    cx.simulate_input("create-name", "Rover");
    fill(cx);
    cx.simulate_click("create-next");
    cx.run_until_parked();
}

fn leaves_for(cx: &mut TestAppContext, route: &str) {
    cx.host().stream::<HostRoute>().send(route.to_owned());
    cx.run_until_parked();
}

fn made_rover() -> Vec<Vec<u8>> {
    vec![view::methods::encode(&ROVER)]
}

#[test]
fn a_create_refused_once_another_form_is_open_is_said_of_the_agent_it_was_for() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.host().never::<OpBulk>();
    sending_rover(&mut cx);
    leaves_for(&mut cx, &format!("create/{PAGER}"));
    assert!(cx.has_text("Run Pager on harness"), "{:?}", cx.texts());
    cx.host().handle::<OpBulk>(|_| {
        Ok(Bulked::Refused {
            frame: [1; 32],
            until: 9_020,
            step: 0,
            refusal: refusal(),
        })
    });
    cx.host().answer_held::<OpBulk>();
    cx.run_until_parked();
    let notice = format!("Creating Rover. {}", said_of_it());
    assert!(cx.has_text(&notice), "{:?}", cx.texts());
    assert!(!cx.has_text(&said_of_it()), "the open form was not refused");
    assert!(cx.has_text("Run Pager on harness"), "{:?}", cx.texts());
}

#[test]
fn a_create_that_lands_leaves_its_reader_where_they_went() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.host().never::<OpBulk>();
    sending_rover(&mut cx);
    leaves_for(&mut cx, &ATLAS.to_string());
    let there = cx.texts();
    cx.host().handle::<OpBulk>(|_| {
        Ok(Bulked::Applied {
            frame: [1; 32],
            until: 9_020,
            outputs: made_rover(),
        })
    });
    cx.host().answer_held::<OpBulk>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), there);
    leaves_for(&mut cx, "stats");
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    let written = cx.field_text("create-system");
    assert_eq!(written.as_deref(), Some(""), "it was sent");
}

#[test]
fn an_agent_taken_back_leaves_its_reader_where_they_went() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.host().never::<Submit<Identity>>();
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    from_menu(&mut cx, "remove");
    assert!(cx.has_text("Taking Scout back"), "{:?}", cx.texts());
    assert!(cx.lies_over_content("agents-doing"));
    leaves_for(&mut cx, &ATLAS.to_string());
    identity_takes(&cx);
    cx.host().answer_held::<Submit<Identity>>();
    cx.run_until_parked();
    assert!(!cx.has_text("Taking Scout back"), "{:?}", cx.texts());
    assert!(cx.find("agent-head").is_some(), "{:?}", cx.texts());
}

#[test]
fn an_act_is_said_to_go_on_once_its_reader_agreed_to_it() {
    const DOING: &str = "Suspending Scout";
    for agrees in [true, false] {
        let (mut cx, _) = seated(Net::default(), EDDY);
        cx.host().never::<Submit<Identity>>();
        cx.host().never::<OpOut>();
        presses(&mut cx, &["agent-12"]);
        from_menu(&mut cx, "suspend");
        assert!(
            !cx.has_text(DOING),
            "they are asked still: {:?}",
            cx.texts()
        );
        cx.host().handle::<OpOut>(move |_| Ok(agrees));
        cx.host().answer_held::<OpOut>();
        cx.run_until_parked();
        assert_eq!(cx.has_text(DOING), agrees, "{:?}", cx.texts());
    }
}

#[test]
fn what_its_reader_declines_is_no_failure_and_leaves_what_they_were_at() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.host().handle::<OpOut>(|_| Ok(false));
    cx.host()
        .refuse::<Submit<Identity>>(CONSENT_REFUSED, "the person did not confirm");
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    from_menu(&mut cx, "suspend");
    assert!(cx.find("agents-notice").is_none(), "{:?}", cx.texts());
    presses(&mut cx, &["agent-rename"]);
    cx.simulate_input("agent-rename-name", "Scout II");
    presses(&mut cx, &["agent-rename-save"]);
    assert_eq!(cx.host().requests::<Submit<Identity>>().len(), 2);
    assert!(cx.find("agents-notice").is_none(), "{:?}", cx.texts());
    let typed = cx.field_text("agent-rename-name");
    assert_eq!(typed.as_deref(), Some("Scout II"));
}

#[test]
fn what_its_reader_was_never_asked_is_told_to_them() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.host().handle::<OpOut>(|_| Ok(false));
    cx.host()
        .refuse::<Submit<Identity>>(NOT_ASKED, "another confirmation waits");
    presses(&mut cx, &["agent-12"]);
    from_menu(&mut cx, "suspend");
    let unasked = Ended::Unsent(Error::new(NOT_ASKED, ""));
    let told = design::ended(&unasked).unwrap();
    assert!(cx.has_text(&told), "{:?}", cx.texts());
}

#[test]
fn a_refusal_stands_until_it_is_put_away_or_something_else_is_asked() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.host()
        .refuse::<Submit<Identity>>(program::code::UNAUTHORIZED, NOT_YOURS);
    let is_said = |cx: &TestAppContext| cx.has_text(&said_of_it());
    presses(&mut cx, &["agent-12"]);
    from_menu(&mut cx, "suspend");
    assert!(is_said(&cx), "{:?}", cx.texts());
    assert!(cx.lies_over_content("agents-notice"));
    presses(&mut cx, &["agents-notice-dismiss"]);
    assert!(!is_said(&cx), "{:?}", cx.texts());
    from_menu(&mut cx, "suspend");
    assert!(is_said(&cx), "{:?}", cx.texts());
    identity_takes(&cx);
    from_menu(&mut cx, "suspend");
    assert!(!is_said(&cx), "{:?}", cx.texts());
}

#[test]
fn the_press_that_was_made_is_busy_and_the_one_beside_it_waits() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.host().never::<Submit<harness::Harness>>();
    presses(
        &mut cx,
        &["agent-12", "agent-tab-conversations", "agent-new-thread"],
    );
    let made = &cx.interactivity("agent-new-thread").aria;
    let beside = &cx.interactivity("agent-fork-thread").aria;
    assert_eq!((made.busy, beside.busy), (true, false));
    assert_eq!(beside.disabled, Some(true));
}

#[test]
fn a_create_with_no_answer_goes_on_once_its_block_says_it_ran() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    let heads = cx.host().stream::<ChainHeads>();
    let _wrote = cx.host().stream::<NamedChanges>();
    cx.host().handle::<ChainTx>(|_| Ok(None));
    cx.host().handle::<OpBulk>(|_| {
        Ok(Bulked::InDoubt {
            frame: [1; 32],
            until: 9_020,
        })
    });
    sending_rover(&mut cx);
    assert!(cx.find("create-next").is_some(), "a block may carry it yet");
    cx.host().handle::<ChainTx>(|_| {
        let receipt = Receipt {
            program: identity::PROGRAM.into(),
            outcome: Outcome::Applied {
                output: view::methods::encode(&made_rover()),
            },
            events: Vec::new(),
            nested: Vec::new(),
        };
        Ok(Some(Located {
            tx: Tx {
                receipt: Some(receipt),
                ..Tx::default()
            },
            ..Located::default()
        }))
    });
    heads.send(Head {
        height: 9_021,
        time: NOW + 11_000,
        ..Head::default()
    });
    cx.run_until_parked();
    assert!(cx.find("create-next").is_none(), "{:?}", cx.texts());
}
