//! What the card says before somebody asks for a vote or casts one, on the network of `asked`: Ada votes for
//! one validator, Bob for two and nobody for the fourth, so three votes pass what they approve.
use std::collections::BTreeSet;

use ::program::MockChain;
use confirming_trait::{Confirming as _, Sending, Words, in_language};

use super::asked::{BOBS, NOTE, asks_for, network, network_with, next_rules, roles, sends};
use super::together::{APP, beside_programs, grant, sets};
use super::*;
use crate::protocol::{Activation, Upgrade};
use crate::{Begin, Part};

fn said(chain: &MockChain, op: &Op, by: AccountNumber, language: &str) -> Words {
    let ctx = chain.host(crate::PROGRAM).query(chain.env(crate::PROGRAM));
    let sending = Sending {
        op: abi::encode(op),
        by: Some(by),
        once_approved: false,
        block_time: None,
    };
    let said = Valset::words(&ctx, sending).unwrap();
    in_language(&said, language).unwrap().clone()
}

fn closes_the_door() -> Motion {
    Motion::Door { open: false }
}

fn rows(words: &Words) -> Vec<(&str, &str)> {
    let facts = words.facts.iter();
    let facts = facts.map(|fact| (fact.label.as_str(), fact.value.as_str()));
    facts.collect()
}

#[test]
fn a_request_says_what_changes_then_who_has_to_approve_and_the_note() {
    let chain = network();
    let ask = asks_for(&closes_the_door());
    let words = said(&chain, &ask, ADA, "en");
    let title = "Computers join this workspace by invite only from now on";
    assert_eq!(words.title, title);
    let both = format!("Nothing changes until account {ADA} and account {BOB} approve.");
    assert_eq!(words.follows, [both]);
    assert_eq!(rows(&words), [("Note", NOTE)]);
    assert!(words.is_whole);
    let korean = said(&chain, &ask, ADA, "ko");
    assert!(korean.title.ends_with('?'));
    assert_eq!(rows(&korean), [("요청 내용", NOTE)]);
}

#[test]
fn a_vote_counts_itself_and_those_cast_before_it() {
    let chain = network();
    let motion = Motion::Door { open: true };
    let vote = Op::Vote(motion.clone());
    let until_ada = format!("Nothing changes until account {ADA} approves.");
    assert_eq!(said(&chain, &vote, BOB, "en").follows, [until_ada]);
    sends(&chain, BOBS, &vote).unwrap();
    assert_eq!(
        said(&chain, &vote, ADA, "en").follows,
        ["It needs no other approval."]
    );
    assert_eq!(
        said(&chain, &asks_for(&motion), ADA, "en").follows,
        ["Nothing changes until you approve. The request comes to you next."]
    );
    let korean = said(&chain, &asks_for(&motion), ADA, "ko");
    let next = "확인하면 승인 요청이 옵니다. 직접 승인해야 적용됩니다.";
    assert_eq!(korean.follows, [next]);
}

#[test]
fn an_op_for_another_program_is_said_in_that_programs_words() {
    let chain = beside_programs();
    let one = sets(&chain, &[APP]);
    for motion in [one.motion(), Motion::Together(vec![one])] {
        let words = said(&chain, &asks_for(&motion), ADA, "en");
        assert_eq!(words.title, "Pages goes back");
        assert_eq!(
            rows(&words),
            [("Takes effect", "once approved"), ("Note", NOTE)]
        );
        assert!(words.follows[0].starts_with("Nothing changes until"));
        assert_eq!(words.follows[1], "It keeps what you wrote.");
    }
}

/// Programs in its own role, which can't ask valset for the time between two blocks while valset asks it.
#[test]
fn an_app_that_a_vote_changes_says_how_long_after_the_approval() {
    let every_second = (
        abi::kernel::validators::BLOCK_TIME_MS.to_owned(),
        abi::encode(&1_000_u64),
    );
    let mut chain = network_with(roles(), [every_second].into());
    chain.seat::<programs::Programs>(programs::PROGRAM);
    let code = chain
        .put_blob(programs::CODE_KIND, b"code".to_vec())
        .unwrap();
    let entry = |program: &str| programs::Entry {
        program: program.into(),
        code,
        params: Vec::new(),
    };
    let roles = chain.env(crate::PROGRAM).roles;
    let fill: BTreeSet<&String> = roles.iter().map(|(_, program)| program).collect();
    let genesis = programs::Genesis {
        programs: fill.into_iter().map(|program| entry(program)).collect(),
        blobs: Vec::new(),
        hooks: Vec::new(),
        roles: roles.clone(),
        founder: None,
        params: Vec::new(),
    };
    chain.init(programs::PROGRAM, &genesis).unwrap();
    let adds = programs::Op::ScheduleOverIn {
        blocks: 60,
        change: Change::Set(entry("acme/pages")),
        expected: None,
    };
    let adds = Part::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(&adds),
        with: Vec::new(),
    };
    let ask = asks_for(&adds.motion());
    let words = said(&chain, &ask, ADA, "en");
    assert_eq!(words.title, "Adds the app pages");
    assert_eq!(rows(&words)[0], ("Full name", "acme/pages"));
    let when = ("Takes effect", "About a minute after the approval");
    assert!(rows(&words).contains(&when), "{words:?}");
    let korean = said(&chain, &ask, ADA, "ko");
    let when = ("적용 시점", "승인 후 약 1분 뒤");
    assert!(rows(&korean).contains(&when), "{korean:?}");
}

#[test]
fn what_is_done_only_beside_another_change_says_which() {
    let chain = beside_programs();
    let words = said(
        &chain,
        &asks_for(&Motion::Together(vec![grant("shell", &[APP])])),
        ADA,
        "en",
    );
    let only = "It is done only if acme/app can be changed in the same request.";
    assert_eq!(words.follows.last().map(String::as_str), Some(only));
}

#[test]
fn rules_that_begin_say_that_no_way_leads_back() {
    let chain = network();
    let begin = next_rules(&chain);
    let Motion::Begin(Begin { previous, version }) = begin else {
        panic!("{begin:?}");
    };
    let next = Activation {
        version,
        from: previous.from + 100,
    };
    let upgrade = Upgrade { previous, next };
    for motion in [
        begin,
        Motion::Upgrade(upgrade),
        Motion::UpgradeVouched(upgrade),
    ] {
        let words = said(&chain, &asks_for(&motion), ADA, "en");
        assert!(words.follows[1].starts_with("This can't be undone."));
    }
}

#[test]
fn a_program_with_no_words_leaves_the_card_to_its_fields_under_who_approves() {
    let chain = beside_programs();
    let words = said(&chain, &asks_for(&grant("shell", &[]).motion()), ADA, "en");
    assert_eq!(words.title, "Something changes in halo");
    assert!(!words.is_whole);
    assert!(words.follows[0].starts_with("Nothing changes until"));
}

#[test]
fn several_changes_stand_under_a_number_each() {
    let chain = beside_programs();
    let parts: Vec<Part> = vec![sets(&chain, &[APP]), grant("shell", &[])];
    let words = said(&chain, &asks_for(&Motion::Together(parts)), ADA, "en");
    assert_eq!(words.title, "2 changes are made together");
    assert_eq!(
        rows(&words)[..3],
        [
            ("1", "Pages goes back. It keeps what you wrote."),
            ("Takes effect", "once approved"),
            ("2", "Something changes in halo"),
        ]
    );
    assert!(!words.is_whole);
}

#[test]
fn a_question_in_a_batch_runs_straight_into_its_condition() {
    let chain = beside_programs();
    let parts = vec![sets(&chain, &[APP]), grant("shell", &[APP])];
    let ask = asks_for(&Motion::Together(parts));
    let korean = said(&chain, &ask, ADA, "ko");
    let (_, grant) = rows(&korean)[2];
    assert!(grant.contains("? acme/app"), "{grant}");
}

#[test]
fn a_seat_taken_says_when_so_few_computers_stop_the_network() {
    let chain = network();
    let demote = Motion::Demote { key: key(4) };
    let ask = asks_for(&demote);
    let words = said(&chain, &ask, ADA, "en");
    assert_eq!(words.title, "node-4 stops being a server");
    let stops = "The workspace will have 3 servers. It stops whenever one is off.";
    assert_eq!(words.follows.last().map(String::as_str), Some(stops));
    let korean = said(&chain, &ask, ADA, "ko");
    assert!(korean.title.ends_with("서버 목록에서 제외할까요?"));
    let stops = "변경 후에는 서버가 3대입니다. 한 대라도 꺼지면 워크스페이스가 멈춥니다.";
    assert_eq!(korean.follows.last().map(String::as_str), Some(stops));
}
