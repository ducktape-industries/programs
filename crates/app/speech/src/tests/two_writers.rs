//! One person answering a ring on two devices, and two owners setting speech at once: an answer given
//! already is not given again, and neither owner's change is gone unseen.
use super::*;

fn decline(ring: &str) -> Op {
    Op::Decline { ring: ring.into() }
}

#[test]
fn a_ring_ended_on_one_device_is_ended_on_the_other() {
    let mut world = world();
    for ring in ["declined", "answered", "missed"] {
        world.ring(CHIEF, ring, world.eddy).unwrap();
    }
    world.send(EDDY, &decline("declined")).unwrap();
    let declined = world.ring_row("declined");
    world.send(EDDY, &decline("declined")).unwrap();
    assert_eq!(world.ring_row("declined"), declined);
    let late = world.open(EDDY, "late", Some("declined")).unwrap_err();
    assert_eq!(late.message, "you declined this call already");
    assert!(world.session("late").is_none());

    world.open(EDDY, "talk", Some("answered")).unwrap();
    let late = world.send(EDDY, &decline("answered")).unwrap_err();
    assert_eq!(late.message, "you answered this call already");
    let again = world.open(EDDY, "again", Some("answered")).unwrap_err();
    assert_eq!(again.message, "you answered this call already");
    assert!(world.session("again").is_none());

    world.after(RING_MS / 1000);
    world.after(1);
    world.send(EDDY, &decline("missed")).unwrap();
    let missed = world.ring_row("missed").unwrap().answer;
    assert_eq!(missed, Some(RingAnswer::RanOut));
}

#[test]
fn a_setup_written_over_one_that_changed_is_refused_and_neithers_words_are_lost() {
    let world = world();
    let write = |setup: &str, over: &str| Op::WriteSetup {
        setup: setup.into(),
        over: over.into(),
    };
    let stands = || {
        let Reply::Setup(kept) = world.chain.query(PROGRAM, &Query::Setup).unwrap() else {
            panic!("Setup answers Setup");
        };
        kept
    };
    let (brief, warm) = (
        r#"{"instructions":"Be brief."}"#,
        r#"{"instructions":"Be warm."}"#,
    );
    world.send(EDDY, &write(brief, SETUP)).unwrap();
    let late = world.send(EDDY, &write(warm, SETUP)).unwrap_err();
    assert_eq!(late.code, code::STALE);
    assert_eq!(stands(), brief);
    world.send(EDDY, &write(brief, SETUP)).unwrap();
    let both = r#"{"instructions":"Be brief and warm."}"#;
    world.send(EDDY, &write(both, brief)).unwrap();
    assert_eq!(stands(), both);
    let stranger = world.send(CHIEF, &write(warm, both)).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    let not_an_object = world.send(EDDY, &write("[1]", both)).unwrap_err();
    assert_eq!(not_an_object.code, code::INVALID_INPUT);
}

#[test]
fn an_owner_changes_words_the_setup_says_once_and_the_rest_stands() {
    let world = world();
    let reword = |find: &str, with: &str| Op::RewordSetup {
        find: find.into(),
        with: with.into(),
    };
    let stands = || {
        let Reply::Setup(kept) = world.chain.query(PROGRAM, &Query::Setup).unwrap() else {
            panic!("Setup answers Setup");
        };
        serde_json::from_str::<Value>(&kept).unwrap()
    };
    let written = r#"{"instructions":"Be \"brief\".\nSpeak English.","delegation":{"responses":{"instructions":"Be quick."}}}"#;
    let write = Op::WriteSetup {
        setup: written.into(),
        over: SETUP.into(),
    };
    world.send(EDDY, &write).unwrap();
    for refused in [
        reword("Speak French.", "Speak Korean."),
        reword("Be ", ""),
        reword("", "Hi"),
    ] {
        let refused = world.send(EDDY, &refused).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    let korean = reword("Speak English.", "Speak \"한국어\". Greet first.");
    let stranger = world.send(CHIEF, &korean).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    assert_eq!(stands(), serde_json::from_str::<Value>(written).unwrap());
    world.send(EDDY, &korean).unwrap();
    world.send(EDDY, &reword("Be quick.", "Be calm.")).unwrap();
    let both = json!({
        "instructions": "Be \"brief\".\nSpeak \"한국어\". Greet first.",
        "delegation": { "responses": { "instructions": "Be calm." } },
    });
    assert_eq!(stands(), both);
}

#[test]
fn two_owners_who_each_let_someone_open_let_both() {
    let world = world();
    let let_open = |account, may| Op::SetOpener { account, may };
    let openers = || {
        let Reply::Openers(kept) = world.chain.query(PROGRAM, &Query::Openers).unwrap() else {
            panic!("Openers answers Openers");
        };
        kept
    };
    world.send(EDDY, &let_open(world.chief, true)).unwrap();
    assert_eq!(openers(), None, "anyone may still");
    let one = world.send(EDDY, &let_open(world.chief, false)).unwrap_err();
    assert_eq!(one.code, code::WRONG_STATE);
    let nobody = Op::SetOpeners {
        accounts: Vec::new(),
    };
    world.send(EDDY, &nobody).unwrap();
    for account in [world.stranger, world.chief, world.stranger] {
        world.send(EDDY, &let_open(account, true)).unwrap();
    }
    let mut both = vec![world.chief, world.stranger];
    both.sort_unstable();
    assert_eq!(openers(), Some(both));
    for _ in 0..2 {
        world.send(EDDY, &let_open(world.chief, false)).unwrap();
        assert_eq!(openers(), Some(vec![world.stranger]));
    }
    let stranger = world.send(CHIEF, &let_open(world.chief, true)).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
}
