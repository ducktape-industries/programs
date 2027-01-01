//! Guards: the keys that sign only once their person was checked, and what is refused without one.

use super::invites::INVITE;
use super::*;
use crate::{Change, Holder, counts};

const FACE: &[u8] = b"alice-face-key";
const WORDS: &[u8] = b"alice-paper-key";
const THIEFS: &[u8] = b"a-key-of-a-thief";

pub(super) fn guard(account: u64, key: &[u8]) -> Op {
    let Op::AddKey {
        scheme,
        label,
        consent,
    } = consented_by(key, account, key, 0)
    else {
        panic!("a key's consent comes in AddKey");
    };
    Op::AddGuard {
        scheme,
        label,
        consent,
        beside: Vec::new(),
    }
}

fn set(keys: &[&[u8]], guards: bool) -> Op {
    let keys = keys.iter().map(|key| key.to_vec()).collect();
    Op::SetGuards { keys, guards }
}

fn remove(account: u64, key: &[u8]) -> Op {
    Op::RemoveKey {
        account,
        key: key.to_vec(),
    }
}

pub(super) fn of(store: &MockHost, account: u64) -> Vec<crate::Key> {
    let page = PageRequest::first(5);
    match query(store, Query::Guards { account, page }) {
        Reply::Guards(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn guards_of(store: &MockHost, account: u64) -> Vec<Vec<u8>> {
    of(store, account)
        .into_iter()
        .map(|guard| guard.key)
        .collect()
}

/// Alice's everyday key, and beside it a guard.
fn guarded() -> (MockHost, u64) {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    run(&store, &signed(&store, ALICE), guard(alice, FACE)).unwrap();
    (store, alice)
}

#[track_caller]
fn wants_a_guard(store: &MockHost, key: &[u8], op: Op) {
    let refused = refused(store, &signed(store, key), op);
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(
        refused.message.contains("checked that it's you"),
        "{}",
        refused.message
    );
    assert!(refused.message.contains("sandbox"), "{}", refused.message);
}

#[test]
fn from_the_first_guard_on_only_a_guard_says_which_keys_the_account_has() {
    let (store, alice) = guarded();
    assert_eq!(guards_of(&store, alice), [FACE.to_vec()]);
    wants_a_guard(&store, ALICE, guard(alice, WORDS));
    wants_a_guard(&store, ALICE, set(&[ALICE], true));
    wants_a_guard(&store, ALICE, set(&[FACE], false));
    wants_a_guard(&store, ALICE, remove(alice, FACE));
    wants_a_guard(&store, SECOND, consented_by(ALICE, alice, SECOND, 0));

    run(&store, &signed(&store, FACE), guard(alice, WORDS)).unwrap();
    let in_by_words = consented_by(WORDS, alice, SECOND, 0);
    run(&store, &signed(&store, SECOND), in_by_words).unwrap();
    assert_eq!(guards_of(&store, alice), [FACE.to_vec(), WORDS.to_vec()]);
    assert!(get(&store, alice).holds(SECOND));
    wants_a_guard(&store, SECOND, remove(alice, ALICE));
}

#[test]
fn the_everyday_key_names_the_first_guards_in_one_op_and_no_other_after_them() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let words = consented_by(ALICE, alice, WORDS, 0);
    run(&store, &signed(&store, WORDS), words).unwrap();
    let with = |other: &[u8]| match guard(alice, FACE) {
        Op::AddGuard {
            scheme,
            label,
            consent,
            ..
        } => Op::AddGuard {
            scheme,
            label,
            consent,
            beside: vec![other.to_vec()],
        },
        other => panic!("{other:?}"),
    };
    let held = refused(&store, &signed(&store, ALICE), with(THIEFS));
    assert_eq!(held.code, code::NOT_FOUND);
    run(&store, &signed(&store, ALICE), with(WORDS)).unwrap();
    assert_eq!(guards_of(&store, alice), [FACE.to_vec(), WORDS.to_vec()]);
    wants_a_guard(&store, ALICE, set(&[ALICE], true));

    let none = set(&[FACE, WORDS], false);
    run(&store, &signed(&store, WORDS), none).unwrap();
    assert!(guards_of(&store, alice).is_empty());
    run(&store, &signed(&store, ALICE), set(&[WORDS, ALICE], true)).unwrap();
    assert_eq!(guards_of(&store, alice), [ALICE.to_vec(), WORDS.to_vec()]);
}

#[test]
fn a_guard_takes_off_an_older_everyday_key_at_once_and_an_older_guard_as_keys_always_did() {
    let (store, alice) = guarded();
    let words = signed_at(&store, FACE, 120).unwrap();
    run(&store, &words, guard(alice, WORDS)).unwrap();
    let by_words = |key: &[u8]| {
        let does = super::agreement::a_press_does(&store, WORDS, key);
        assert_eq!(does, crate::Removal::Now);
        let words = signed_at(&store, WORDS, 130).unwrap();
        run(&store, &words, remove(alice, key)).unwrap();
        get(&store, alice).holds(key)
    };
    assert!(!by_words(ALICE), "the everyday key is older");
    assert!(
        !by_words(FACE),
        "of two guards the younger alone takes the older"
    );
    assert_eq!(guards_of(&store, alice), [WORDS.to_vec()]);
}

#[test]
fn a_phone_that_recovery_words_let_in_takes_the_lost_phones_guard_off_alone() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    super::agreement::puts_its_words_on(&store, 0, 100);
    run(&store, &signed(&store, ALICE), guard(alice, FACE)).unwrap();
    run(&store, &signed(&store, FACE), set(&[WORDS], true)).unwrap();
    let mac = signed_at(&store, FACE, 120).unwrap();
    run(&store, &mac, guard(alice, b"alice-mac-finger")).unwrap();
    let words = signed_at(&store, WORDS, 130).unwrap();
    run(&store, &words, guard(alice, b"alice-new-face")).unwrap();

    let new_phone = signed_at(&store, b"alice-new-face", 140).unwrap();
    run(&store, &new_phone, remove(alice, FACE)).unwrap();
    assert!(!get(&store, alice).holds(FACE));

    let finger = signed_at(&store, b"alice-mac-finger", 150).unwrap();
    let does = super::agreement::a_press_does(&store, b"alice-mac-finger", WORDS);
    let first_of_two = crate::Removal::Agrees {
        agreed: 1,
        needed: 2,
    };
    assert_eq!(does, first_of_two);
    run(&store, &finger, remove(alice, WORDS)).unwrap();
    assert!(get(&store, alice).holds(WORDS));
}

#[test]
fn words_that_are_a_guard_agree_with_a_phone_they_let_in_before_they_were_published() {
    let (store, alice) = guarded();
    run(&store, &signed(&store, FACE), guard(alice, WORDS)).unwrap();
    let words = signed_at(&store, WORDS, 130).unwrap();
    run(&store, &words, guard(alice, b"alice-new-face")).unwrap();
    super::agreement::publishes_its_words(&store, WORDS, 131);

    let new_phone = signed_at(&store, b"alice-new-face", 140).unwrap();
    run(&store, &new_phone, remove(alice, FACE)).unwrap();
    assert!(!get(&store, alice).holds(FACE));
}

#[test]
fn an_everyday_key_takes_itself_off_and_the_last_guard_leaves_the_account_as_it_was() {
    let (store, alice) = guarded();
    let second = consented_by(FACE, alice, SECOND, 0);
    run(&store, &signed(&store, SECOND), second).unwrap();
    run(&store, &signed(&store, SECOND), remove(alice, SECOND)).unwrap();
    assert!(!get(&store, alice).holds(SECOND));

    run(&store, &signed(&store, FACE), set(&[FACE], false)).unwrap();
    assert!(guards_of(&store, alice).is_empty());
    let as_before = consented_by(ALICE, alice, SECOND, 1);
    run(&store, &signed(&store, SECOND), as_before).unwrap();
}

#[test]
fn whoever_has_the_everyday_key_puts_no_key_on_an_agent_that_votes_for_its_person() {
    let store = memory();
    super::entrusted::every_program_runs_the_shop(&store);
    let alice = create(&store, ALICE, "Alice");
    let agent = create_agent(&store, ALICE, "Scout");
    let vote = Op::Entrust {
        to: Holder::Account(agent),
        managed_by: Some(alice),
        ops: vec![super::entrusted::of_the_shop("count_vote")],
    };
    let entrusts = |by: &[u8]| run(&store, &signed(&store, by), vote.clone());
    entrusts(ALICE).unwrap();
    run(&store, &signed(&store, ALICE), guard(alice, FACE)).unwrap();

    wants_a_guard(&store, ALICE, agent_key(agent, THIEFS, 0));
    let hers = |script| Op::SetScript {
        account: agent,
        script,
    };
    wants_a_guard(&store, ALICE, hers(Some(script("a-thief/program"))));
    let another = |changes| Op::MakeAgent {
        name: "Helper".into(),
        manager: None,
        changes,
    };
    let run_by_a_thief = vec![Change::Script(Some(script("a-thief/program")))];
    wants_a_guard(&store, ALICE, another(run_by_a_thief));
    run(&store, &signed(&store, ALICE), another(Vec::new())).unwrap();
    let to_bob = Op::SetManager {
        account: agent,
        manager: create(&store, BOB, "Bob"),
    };
    wants_a_guard(&store, ALICE, to_bob);
    wants_a_guard(&store, ALICE, vote.clone());

    add_agent_key(&store, FACE, agent, BOT).unwrap();
    wants_a_guard(&store, ALICE, remove(agent, BOT));
    run(&store, &signed(&store, ALICE), hers(None)).unwrap();
    entrusts(FACE).unwrap();
}

#[test]
fn an_agent_puts_no_guard_on_itself_whether_its_program_sends_it_or_a_key_of_its_own() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let agent = create_agent(&store, ALICE, "Scout");
    add_agent_key(&store, ALICE, agent, BOT).unwrap();
    let sent = Origin::Program("a-harness".into());
    let by_its_program = env(sent, Some(Principal::Account(agent)), 100);
    for by in [by_its_program, signed(&store, BOT)] {
        for op in [guard(agent, THIEFS), set(&[BOT], true)] {
            assert_eq!(refused(&store, &by, op).code, code::UNAUTHORIZED);
        }
    }
    assert_eq!(keys_of(&get(&store, agent)), [BOT.to_vec()]);
    assert!(of(&store, agent).is_empty());
}

#[test]
fn a_guard_that_leaves_and_comes_back_is_an_everyday_key() {
    let (store, alice) = guarded();
    run(&store, &signed(&store, FACE), guard(alice, WORDS)).unwrap();
    let words = signed_at(&store, WORDS, 130).unwrap();
    run(&store, &words, remove(alice, FACE)).unwrap();
    let back = consented_by(WORDS, alice, FACE, 1);
    run(&store, &signed(&store, FACE), back).unwrap();
    assert_eq!(guards_of(&store, alice), [WORDS.to_vec()]);
    wants_a_guard(&store, FACE, guard(alice, THIEFS));
}

#[test]
fn what_only_gives_a_power_up_counts_nowhere_and_what_gives_one_does() {
    let account = 3;
    assert!(counts(&remove(account, ALICE)));
    assert!(counts(&agent_key(account, BOT, 0)));
    for gives_up in [
        Op::Suspend { account },
        Op::Pause {
            account,
            paused: true,
        },
        Op::WithdrawInvite {
            key: INVITE.to_vec(),
        },
        Op::AskMeAgain,
        Op::SetScript {
            account,
            script: None,
        },
    ] {
        assert!(!counts(&gives_up), "{gives_up:?}");
    }
}

#[test]
fn nobody_is_let_in_without_the_persons_guard_and_an_invite_is_withdrawn_by_any_key() {
    let (store, alice) = guarded();
    super::nodes::leads_by(&store, vec![super::nodes::relay()], &[]);
    let key = || INVITE.to_vec();
    for op in [
        Op::Invite { key: key() },
        Op::InviteFor {
            key: key(),
            minutes: 60,
        },
        Op::InviteNode {
            key: Some(key()),
            owner: None,
        },
    ] {
        wants_a_guard(&store, ALICE, op.clone());
        Identity::execute(&store.exec(signed(&store, FACE)), op).unwrap();
        store.take_output();
        assert_eq!(super::nodes::invite_stands(&store), Some(alice));
        let withdraw = Op::WithdrawInvite { key: key() };
        run(&store, &signed(&store, ALICE), withdraw).unwrap();
    }
}

#[test]
fn any_key_pauses_an_agent_and_only_the_guard_ends_it() {
    let (store, _) = guarded();
    let [one, another] = ["Scout", "Pager"].map(|name| create_agent(&store, ALICE, name));
    let account = one;
    for paused in [true, false] {
        run(
            &store,
            &signed(&store, ALICE),
            Op::Pause { account, paused },
        )
        .unwrap();
    }
    let accounts = vec![another];
    for op in [Op::Revoke { account }, Op::RevokeMany { accounts }] {
        wants_a_guard(&store, ALICE, op.clone());
        run(&store, &signed(&store, FACE), op).unwrap();
    }
    for agent in [one, another] {
        assert!(get(&store, agent).revoked());
    }
}

#[test]
fn a_reader_key_needs_no_guard_since_it_goes_with_the_key_that_added_it() {
    let (store, alice) = guarded();
    let reads = || super::readers::reads_as(&store, BOT).unwrap();
    let adds = super::readers::add_reader(alice, BOT);
    run(&store, &signed(&store, ALICE), adds).unwrap();
    assert_eq!(reads(), Some(alice));
    run(&store, &signed(&store, FACE), remove(alice, ALICE)).unwrap();
    assert_eq!(reads(), None);
}

#[test]
fn the_older_spelling_of_act_as_takes_the_same_guard() {
    let town = super::entrusted::town();
    super::checks_proofs(town.chain.host(crate::PROGRAM));
    town.signs(ALICE, &guard(town.alice, FACE)).unwrap();
    let op = Op::DoAgreed {
        account: town.bob,
        by: town.alice,
        ops: Vec::new(),
    };
    assert!(counts(&op));
    let refused = town.signs(ALICE, &op).unwrap_err();
    assert!(
        refused.message.contains("checked that it's you"),
        "{refused:?}"
    );
}
