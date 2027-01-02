//! Two people in one call acting at once, or one person on two devices, as each sees it: how the
//! thing stands, who did it, and no room that is not there.
use super::*;

/// The line with `me`'s next op reaching the chain only after `first` did.
fn beaten_by(line: &mut Line, who: u64, first: Op) {
    let (chain, now, log) = (line.chain.clone(), line.now.clone(), line.sent.clone());
    let first = RefCell::new(Some(first));
    line.cx.host().handle::<Submit<Calls>>(move |op| {
        log.borrow_mut().push(op.clone());
        if let Some(first) = first.borrow_mut().take() {
            run(&chain, now.get(), who, first).expect("the first lands");
        }
        Ok(match run(&chain, now.get(), ME, op) {
            Ok(()) => view::testing::applied(Vec::new()),
            Err(refusal) => view::methods::Submitted::Refused {
                frame: [0; 32],
                until: 0,
                refusal,
            },
        })
    });
}

fn ada_rings_you(touch: bool) -> Line {
    let mut line = line(touch);
    let start = Op::Start {
        call: ADAS.into(),
        invited: vec![ME],
    };
    line.block(ADA, start);
    line
}

/// You and Ada in her call, Bo at its door.
fn bo_knocks() -> Line {
    let (mut line, _, _) = in_adas_call(false);
    line.block(BO, Op::Knock { call: ADAS.into() });
    line
}

#[track_caller]
fn says(line: &Line, words: &str) {
    assert!(line.cx.has_text(words), "{:?}", line.cx.texts());
}

#[test]
fn a_join_the_call_ended_before_takes_you_out_of_its_room() {
    for touch in [false, true] {
        let mut line = ada_rings_you(touch);
        beaten_by(&mut line, ADA, Op::End { call: ADAS.into() });
        line.route.send(format!("call/{ADAS}"));
        line.cx.run_until_parked();
        assert!(line.cx.find("huddle-leave").is_none(), "no room is there");
        says(&line, "The call ended.");
        assert_eq!(farewell(&line), None, "nothing left to leave");
    }
}

#[test]
fn a_join_the_caller_took_you_out_before_says_who_did() {
    let (mut line, _, key) = in_adas_call(false);
    let take_out = Op::TakeOut {
        call: ADAS.into(),
        account: ME,
    };
    line.block(ADA, take_out);
    line.tell(&key, up());
    line.tell(&key, waiting());
    assert!(line.cx.find("huddle-leave").is_none());
    says(&line, "Account 2 took you out of the call.");
}

#[test]
fn a_call_that_goes_on_without_you_is_not_said_to_have_ended() {
    let (mut line, tracks, _) = in_adas_call(false);
    line.block(ME, Op::Leave { call: ADAS.into() });
    tracks.refuse("not_granted", "the grant was taken back");
    line.cx.run_until_parked();
    says(&line, "You are no longer in the call.");
    assert!(!line.cx.has_text("The call ended."));
}

#[test]
fn a_knock_someone_else_answered_first_says_who_and_what() {
    let mut line = bo_knocks();
    let admit = Op::Admit {
        call: ADAS.into(),
        account: BO,
    };
    beaten_by(&mut line, ADA, admit);
    line.cx.simulate_click(&format!("huddle-turn-away-{BO}"));
    line.cx.run_until_parked();
    line.wrote();
    says(&line, "Account 2 let account 3 in already.");

    let mut line = bo_knocks();
    let turn_away = Op::TurnAway {
        call: ADAS.into(),
        account: BO,
    };
    beaten_by(&mut line, ADA, turn_away);
    line.cx.simulate_click(&format!("huddle-admit-{BO}"));
    line.cx.run_until_parked();
    line.wrote();
    says(&line, "Account 2 turned account 3 away already.");
}

#[test]
fn a_knock_taken_back_as_you_turn_it_away_is_gone_without_a_word() {
    let mut line = bo_knocks();
    beaten_by(&mut line, BO, Op::Leave { call: ADAS.into() });
    line.cx.simulate_click(&format!("huddle-turn-away-{BO}"));
    line.cx.run_until_parked();
    line.wrote();
    let turn_away = Op::TurnAway {
        call: ADAS.into(),
        account: BO,
    };
    assert_eq!(line.sent.borrow().last(), Some(&turn_away));
    assert!(line.cx.find("huddle-knocks").is_none());
    let texts = line.cx.texts();
    let said = texts.iter().any(|text| text.contains("at the door"));
    assert!(!said, "{texts:?}");
}

#[test]
fn a_knock_taken_back_as_you_let_it_in_says_to_invite_them() {
    let mut line = bo_knocks();
    beaten_by(&mut line, BO, Op::Leave { call: ADAS.into() });
    line.cx.simulate_click(&format!("huddle-admit-{BO}"));
    line.cx.run_until_parked();
    line.wrote();
    says(
        &line,
        "Account 3 is not at the door: invite them instead. Nobody waits there now.",
    );
}

#[test]
fn a_ring_answered_on_another_device_is_not_declined_from_this_one() {
    let mut line = ada_rings_you(false);
    beaten_by(&mut line, ME, Op::Join { call: ADAS.into() });
    line.cx.simulate_click(&format!("huddle-decline-{ADAS}"));
    line.cx.run_until_parked();
    says(&line, "You are in the call already: leave it.");
}

#[test]
fn a_knock_withdrawn_on_another_device_waits_no_more_on_this_one() {
    let mut line = line(false);
    adas_alone(&mut line);
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-ask");
    line.cx.run_until_parked();
    line.wrote();
    says(&line, "Waiting for someone to let you in");
    line.block(ME, Op::Leave { call: ADAS.into() });
    says(&line, "ada is in a call");
    assert!(
        line.cx.find("huddle-ask").is_some(),
        "asked again from here"
    );
}
