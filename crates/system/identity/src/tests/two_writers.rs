// Two who change one account at the same moment, two people who run an agent or one person's two
// devices, in both orders: both changes stand, and what stands already is no failure.

use super::foreign::picture;
use super::*;

fn agent_of_alice(store: &MockHost) -> u64 {
    create(store, ALICE, "Alice");
    run(
        store,
        &signed(store, SECOND),
        consented_by(ALICE, 1, SECOND, 0),
    )
    .unwrap();
    let agent = create_agent(store, ALICE, "Scout");
    add_agent_key(store, ALICE, agent, BOT).unwrap();
    agent
}

fn later(store: &MockHost, key: &[u8]) -> Env {
    Env {
        time: 190,
        ..signed(store, key)
    }
}

fn answers(store: &MockHost, account: u64) -> Ownership {
    match query(store, Query::Answers { account }) {
        Reply::Answers(Some(answers)) => answers,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_picture_set_beside_a_bio_or_a_name_stays() {
    for picture_first in [true, false] {
        let store = memory();
        let agent = agent_of_alice(&store);
        let face = picture(&store, b"scout at the pond");
        let mut ops = vec![
            (
                ALICE,
                Op::SetAvatar {
                    account: agent,
                    avatar: Some(face),
                },
            ),
            (
                BOT,
                Op::SetBio {
                    account: agent,
                    bio: Some(" Looks things up ".into()),
                },
            ),
            (
                SECOND,
                Op::SetName {
                    account: agent,
                    name: "Pathfinder".into(),
                },
            ),
        ];
        if !picture_first {
            ops.reverse();
        }
        for (key, op) in ops {
            run(&store, &signed(&store, key), op).unwrap();
        }
        let card = get(&store, agent).card;
        assert_eq!(card.avatar, Some(face));
        assert_eq!(card.bio.as_deref(), Some("Looks things up"));
        assert_eq!(card.name, "Pathfinder");
    }
}

#[test]
fn what_stands_already_is_set_again_without_a_write() {
    let store = memory();
    let agent = agent_of_alice(&store);
    let face = picture(&store, b"scout at the pond");
    let (avatar, bio) = (Some(face), Some("Looks things up".to_owned()));
    let profile = Op::SetProfile {
        account: agent,
        avatar,
        bio: bio.clone(),
    };
    let working = Op::SetStatus {
        account: agent,
        text: Some("Working".into()),
    };
    run(&store, &signed(&store, ALICE), profile.clone()).unwrap();
    run(&store, &signed(&store, BOT), working.clone()).unwrap();
    let account = get(&store, agent);
    let status = query(&store, Query::Status { account: agent });
    let same = [
        profile,
        working,
        Op::SetAvatar {
            account: agent,
            avatar,
        },
        Op::SetBio {
            account: agent,
            bio,
        },
        Op::SetName {
            account: agent,
            name: " Scout ".into(),
        },
        Op::Resume { account: agent },
        Op::SetManager {
            account: agent,
            manager: 1,
        },
    ];
    for op in same {
        run(&store, &later(&store, ALICE), op).unwrap();
    }
    assert_eq!(get(&store, agent), account);
    assert_eq!(query(&store, Query::Status { account: agent }), status);
}

#[test]
fn two_who_suspend_resume_or_revoke_one_agent_both_find_it_so() {
    let store = memory();
    let agent = agent_of_alice(&store);
    let other = create_agent(&store, ALICE, "Rotor");
    let twice = |op: fn(u64) -> Op, note: Option<&str>| {
        for key in [ALICE, SECOND] {
            run(&store, &signed(&store, key), op(agent)).unwrap();
            assert_eq!(design::note(&get(&store, agent).kind()), note);
        }
    };
    twice(|account| Op::Suspend { account }, Some("suspended"));
    twice(|account| Op::Resume { account }, None);
    twice(|account| Op::Revoke { account }, Some("revoked"));

    let both = Op::RevokeMany {
        accounts: vec![agent, other],
    };
    run(&store, &signed(&store, SECOND), both).unwrap();
    assert!(get(&store, other).revoked(), "the one still there goes too");
}

#[test]
fn two_who_hand_one_agent_on_are_told_who_manages_it() {
    let store = memory();
    let agent = agent_of_alice(&store);
    let bob = create(&store, BOB, "Bob");
    let hand = |manager| Op::SetManager {
        account: agent,
        manager,
    };
    run(&store, &signed(&store, ALICE), hand(bob)).unwrap();
    run(&store, &signed(&store, SECOND), hand(bob)).unwrap();
    let rename = Op::SetName {
        account: agent,
        name: "Pathfinder".into(),
    };
    let refused = refused(&store, &signed(&store, SECOND), rename);
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(
        refused.message,
        format!(
            "Scout (account {agent}) is changed by its manager, account {bob}, or by itself. Ask Bob (account {bob}) to send this op"
        )
    );
}

#[test]
fn a_key_added_or_removed_twice_is_there_or_gone_once() {
    let store = memory();
    let agent = agent_of_alice(&store);
    let join = consented_by(ALICE, 1, SPARE, 0);
    run(&store, &signed(&store, SPARE), join.clone()).unwrap();
    let account = get(&store, 1);
    run(&store, &later(&store, SPARE), join).unwrap();
    assert_eq!(get(&store, 1), account);

    let again = refused(&store, &signed(&store, SECOND), agent_key(agent, BOT, 1));
    assert_eq!(again.code, code::ALREADY_EXISTS);

    let remove = |account: u64, key: &[u8]| Op::RemoveKey {
        account,
        key: key.to_vec(),
    };
    for (account, key) in [(1, SPARE), (agent, BOT)] {
        for by in [ALICE, SECOND] {
            run(&store, &signed(&store, by), remove(account, key)).unwrap();
            assert!(!get(&store, account).holds(key));
        }
        let never_there = refused(&store, &signed(&store, SECOND), remove(account, b"typo"));
        assert_eq!(never_there.code, code::NOT_FOUND);
    }
    assert!(get(&store, 1).holds(ALICE));
    assert!(get(&store, 1).holds(SECOND));
}

#[test]
fn two_who_narrow_one_agent_to_two_people_keep_both() {
    let (bob, forge) = (Party::Account(18), Party::Program("forge".into()));
    for (first, second) in [(&bob, &forge), (&forge, &bob)] {
        let store = memory();
        let agent = agent_of_alice(&store);
        let narrow = |party: &Party| Op::NarrowTo {
            account: agent,
            party: party.clone(),
        };
        run(&store, &signed(&store, ALICE), narrow(first)).unwrap();
        run(&store, &signed(&store, SECOND), narrow(second)).unwrap();
        run(&store, &signed(&store, ALICE), narrow(second)).unwrap();
        let Ownership::Listed(listed) = answers(&store, agent) else {
            panic!("it answers those it is told");
        };
        assert_eq!(listed.len(), 2);
        for party in [&bob, &forge] {
            assert!(listed.contains(party));
        }
        let to_its_manager = Op::NarrowTo {
            account: agent,
            party: Party::Account(1),
        };
        run(&store, &signed(&store, ALICE), to_its_manager).unwrap();
        assert_eq!(answers(&store, agent), Ownership::Listed(listed));
    }
}
