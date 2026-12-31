// The program natively over `program::MockHost`, at its own boundary.

use ::program::implements::Called;
use ::program::{Env, Error, MockHost, Origin, Principal, Program, code};
use identity_role::mock::HostIdentity as _;

use abi::open::{Later, Open};
use identity_role::mock::Roster;
use identity_role::{AccountNumber, Category, Kind, Profile, Standing};
use programs::{Change, Scheduled};
use store::PageRequest;

use crate::{
    Adopted, Genesis, Grant, INVITE_NAMESPACE, Invite, Member, Membership, Motion, Op, Outcome,
    Pending, Query, QueryPolicy, Reply, Role, Valset, VoteCame, VoteEnd, Voted, Waiting,
    WhichComputers, WhichVotes,
};

mod asked;
mod askers;
mod closed;
mod confirming;
mod ended;
mod ends;
mod entrusted;
mod followed;
mod founding;
mod notices;
mod passed;
mod protocol;
mod seating;
mod settings;
mod together;
mod two_writers;
mod web;
mod whole;

const NETWORK: &[u8] = b"net";
const TIME: u64 = 1_000;

fn key(n: u8) -> Vec<u8> {
    vec![n; 32]
}

fn env(origin: Origin) -> Env {
    Env {
        chain_id: NETWORK.to_vec(),
        height: 3,
        time: TIME,
        origin,
        sender: None,
        ..MockHost::env(crate::PROGRAM)
    }
}

fn halo(n: u8) -> String {
    format!("node-{n}.example.org:9100")
}

fn member(n: u8) -> Member {
    Member {
        key: key(n),
        address: Some(format!("node-{n}")),
        halo: halo(n),
    }
}

fn membership(n: u8, role: Role) -> Membership {
    Membership {
        key: key(n),
        address: Some(format!("node-{n}")),
        halo: halo(n),
        role,
    }
}

fn reads_invites() -> MockHost {
    let store = MockHost::default();
    store.borrow_mut().verifier = Some(Box::new(|_, key, namespace, message, signature| {
        namespace == INVITE_NAMESPACE && signature == [key, message].concat()
    }));
    store
}

fn found(validators: &[u8], member_cap: u32) -> Result<MockHost, Error> {
    let store = reads_invites();
    let genesis = abi::encode(&Genesis {
        validators: validators.iter().rev().map(|n| member(*n)).collect(),
        member_cap,
        queries: valset_contract::QueryPolicy::Signed,
    });
    Valset::init(&store.exec(env(Origin::Root)), &genesis)?;
    Ok(store)
}

fn founded() -> MockHost {
    found(&[1, 2], 8).unwrap()
}

fn run(store: &MockHost, signer: u8, op: Op) -> Result<(), Error> {
    store.attempt(|| Valset::execute(&store.exec(env(Origin::Signed(key(signer)))), op))
}

fn refused(store: &MockHost, signer: u8, op: Op) -> String {
    store
        .refused(|| Valset::execute(&store.exec(env(Origin::Signed(key(signer)))), op))
        .code
}

fn enroll(n: u8, invite: Option<Invite>) -> Op {
    Op::Enroll {
        address: Some(format!("node-{n}")),
        halo: halo(n),
        invite,
    }
}

fn vote(store: &MockHost, voter: u8, motion: Motion) -> Result<Voted, Error> {
    run(store, voter, Op::Vote(motion))?;
    Ok(abi::decode(&store.take_output()).unwrap())
}

fn pass(store: &MockHost, voters: &[u8], motion: Motion) {
    let (last, first) = voters.split_last().unwrap();
    for voter in first {
        let counted = vote(store, *voter, motion.clone()).unwrap();
        assert!(matches!(counted, Voted::Counted { .. }), "{counted:?}");
    }
    assert_eq!(vote(store, *last, motion).unwrap(), Voted::Enacted);
}

const LISTENER: &str = "acme/subscriptions";

fn votes_heard(store: &MockHost, voter: u8, height: u64, motion: Motion) -> Result<(), Error> {
    let env = Env {
        height,
        roles: MockHost::roles_with(subscriptions_trait::NAME, LISTENER),
        ..env(Origin::Signed(key(voter)))
    };
    store.attempt(|| Valset::execute(&store.exec(env), Op::Vote(motion)))
}

fn told_apart(store: &MockHost) -> Vec<(String, Vec<u8>)> {
    let sent = store.take_emissions().into_iter();
    let apart = sent.filter(|message| message.target != MockHost::role(abi::role::AWAITS));
    let told = apart.map(|message| {
        assert_eq!(message.target, MockHost::role(abi::role::SCHEDULER));
        assert!(message.reply, "the scheduler's refusal undoes no vote");
        match abi::decode(&message.payload).unwrap() {
            scheduler_role::Op::Book {
                target, payload, ..
            } => (target, payload),
            other => panic!("{other:?}"),
        }
    });
    told.collect()
}

fn announced(store: &MockHost) -> Vec<(String, Adopted)> {
    let told = told_apart(store).into_iter();
    let announced = told.filter(|(target, _)| target == LISTENER);
    let opened = |payload: &[u8]| Called::opened::<subscriptions_trait::Op, _>(payload);
    let read = announced.filter_map(|(_, payload)| match opened(&payload) {
        Some(subscriptions_trait::Op::Announce {
            announced: mut said,
            ..
        }) => {
            let address = said.addresses.remove(0);
            Some((address, abi::decode(&said.event).unwrap()))
        }
        Some(subscriptions_trait::Op::Subscribe { .. }) => None,
        other => panic!("{other:?}"),
    });
    read.collect()
}

fn signed(issuer: u8, grant: Grant) -> Invite {
    let signature = [key(issuer), grant.preimage()].concat();
    Invite {
        issuer: key(issuer),
        grant,
        signature,
    }
}

fn invite(issuer: u8, nonce: u8) -> Invite {
    signed(
        issuer,
        Grant {
            network: NETWORK.to_vec(),
            nonce: [nonce; 16],
            expires: TIME + 1,
        },
    )
}

fn ask(store: &MockHost, query: Query) -> Reply {
    Valset::query(&store.query(env(Origin::Root)), query).unwrap()
}

fn held(store: &MockHost, n: u8) -> Option<Membership> {
    match ask(store, Query::Membership { key: key(n) }) {
        Reply::Membership(membership) => membership,
        other => panic!("{other:?}"),
    }
}

fn validators(store: &MockHost) -> Vec<Vec<u8>> {
    match ask(store, Query::Validators) {
        Reply::Validators(validators) => {
            let named = whole::keys(&whole::now(store), WhichComputers::Validators);
            assert_eq!(named, validators);
            validators
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn founding_seats_the_validators_in_key_order() {
    let store = founded();
    assert_eq!(validators(&store), [key(1), key(2)]);
    let Reply::Members(members) = ask(&store, Query::Members) else {
        panic!()
    };
    assert_eq!(members[0], member(1));
}

#[test]
fn founding_more_validators_than_the_cap_is_refused() {
    let refused = found(&[1, 2], 1).err();
    assert_eq!(refused.map(|error| error.code), Some(code::CAPACITY.into()));
}

#[test]
fn founding_a_validator_at_a_halo_address_no_member_dials_is_refused() {
    for unregistrable in [
        "0.0.0.0:9100",
        "127.0.0.1:9100",
        "[::1]:9100",
        "localhost:9100",
    ] {
        let genesis = abi::encode(&Genesis {
            validators: vec![
                member(1),
                Member {
                    halo: unregistrable.into(),
                    ..member(2)
                },
            ],
            member_cap: 8,
            queries: valset_contract::QueryPolicy::Signed,
        });
        let store = MockHost::default();
        let refused = Valset::init(&store.exec(env(Origin::Root)), &genesis).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{unregistrable}");
        assert!(refused.message.starts_with("halo: "), "{refused:?}");
    }
}

#[test]
fn only_a_signed_frame_writes() {
    let store = founded();
    for origin in [Origin::Root, Origin::Program("probe".into())] {
        let refusal = store.refused(|| Valset::execute(&store.exec(env(origin)), enroll(3, None)));
        assert_eq!(refusal.code, code::UNAUTHORIZED);
    }
}

#[test]
fn the_closed_door_refuses_an_uninvited_stranger() {
    let store = founded();
    assert_eq!(refused(&store, 3, enroll(3, None)), code::UNAUTHORIZED);
    assert_eq!(held(&store, 3), None);
}

#[test]
fn an_invite_admits_a_resident_once() {
    let store = founded();
    let ticket = invite(1, 7);
    run(&store, 3, enroll(3, Some(ticket.clone()))).unwrap();
    assert_eq!(held(&store, 3), Some(membership(3, Role::Resident)));
    assert_eq!(validators(&store), [key(1), key(2)]);
    assert_eq!(
        refused(&store, 4, enroll(4, Some(ticket))),
        code::WRONG_STATE
    );
    run(&store, 4, enroll(4, Some(invite(2, 7)))).unwrap();
}

#[test]
fn an_invite_its_issuer_took_back_admits_no_one() {
    let store = founded();
    let nonce = [7; 16];
    run(&store, 1, Op::WithdrawInvite { nonce }).unwrap();
    assert_eq!(
        refused(&store, 3, enroll(3, Some(invite(1, 7)))),
        code::WRONG_STATE
    );
    assert_eq!(held(&store, 3), None);
    run(&store, 3, enroll(3, Some(invite(2, 7)))).unwrap();
    assert_eq!(
        refused(&store, 2, Op::WithdrawInvite { nonce }),
        code::WRONG_STATE
    );
    assert_eq!(
        refused(&store, 3, Op::WithdrawInvite { nonce }),
        code::UNAUTHORIZED
    );
}

#[test]
fn an_expired_foreign_forged_or_resident_issued_invite_is_refused() {
    let store = founded();
    let expired = signed(
        1,
        Grant {
            expires: TIME,
            ..invite(1, 1).grant
        },
    );
    assert_eq!(
        refused(&store, 3, enroll(3, Some(expired))),
        code::INVALID_INPUT
    );
    let foreign = signed(
        1,
        Grant {
            network: b"elsewhere".to_vec(),
            ..invite(1, 2).grant
        },
    );
    assert_eq!(
        refused(&store, 3, enroll(3, Some(foreign))),
        code::INVALID_INPUT
    );
    let forged = Invite {
        signature: invite(9, 3).signature,
        ..invite(1, 3)
    };
    assert_eq!(
        refused(&store, 3, enroll(3, Some(forged))),
        code::UNAUTHORIZED
    );
    run(&store, 3, enroll(3, Some(invite(1, 4)))).unwrap();
    assert_eq!(
        refused(&store, 4, enroll(4, Some(invite(3, 5)))),
        code::UNAUTHORIZED
    );
    let stranger = invite(9, 6);
    assert_eq!(
        refused(&store, 4, enroll(4, Some(stranger))),
        code::UNAUTHORIZED
    );
}

const ASK_THE_PEOPLE: &str = "Ask the person who manages each validator's computer";
const ASK_THEM_ALL: &str = "ask them all at once by sending valset {\"propose\":{\"motion\":";

fn with_approvals(env: Env) -> Env {
    Env {
        roles: MockHost::roles_with(abi::role::APPROVALS, approvals::PROGRAM),
        ..env
    }
}

#[test]
fn who_may_not_vote_is_told_whom_to_ask() {
    let store = founded();
    let refused = |env, op| {
        let refused = store.refused(|| Valset::execute(&store.exec(env), op));
        refused.message
    };
    let door = || Motion::Door { open: true };
    let stranger = || env(Origin::Signed(key(9)));
    let said = refused(stranger(), Op::Vote(door()));
    assert!(said.contains(ASK_THE_PEOPLE), "{said}");
    let said = refused(with_approvals(stranger()), Op::Vote(door()));
    assert!(said.contains(ASK_THEM_ALL), "{said}");
    let said = refused(with_approvals(stranger()), Op::Unvote(door()));
    assert!(!said.contains(ASK_THEM_ALL), "{said}");
}

#[test]
fn an_agent_whose_vote_no_key_signed_is_told_how_people_are_asked_for_it() {
    let carried = || Env {
        sender: Some(Principal::Account(21)),
        ..env(Origin::Signed(Vec::new()))
    };
    let refused = |store: &MockHost, env, op| {
        let refused = store.refused(|| Valset::execute(&store.exec(env), op));
        refused.message
    };
    let vote = || {
        Op::Vote(Motion::Role {
            role: "crosspond".into(),
            op: vec![1],
        })
    };
    let said = refused(&delegated(), carried(), vote());
    let ask = format!("Ask account {ADA} to send this op");
    assert!(said.contains(&ask), "{said}");
    let said = refused(&delegated(), with_approvals(carried()), vote());
    assert!(said.contains(ASK_THEM_ALL), "{said}");
    let store = founded();
    let said = refused(&store, carried(), Op::Unvote(Motion::Door { open: true }));
    assert!(said.contains(ASK_THE_PEOPLE), "{said}");
    assert!(!refused(&store, carried(), Op::Leave).contains("Ask"));
}

#[test]
fn an_open_door_admits_without_an_invite() {
    let store = founded();
    pass(&store, &[1, 2], Motion::Door { open: true });
    run(&store, 3, enroll(3, None)).unwrap();
    assert_eq!(held(&store, 3), Some(membership(3, Role::Resident)));
    let again = vote(&store, 1, Motion::Door { open: true }).unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE);
    pass(&store, &[1, 2], Motion::Door { open: false });
    assert_eq!(refused(&store, 4, enroll(4, None)), code::UNAUTHORIZED);
}

fn queries(store: &MockHost) -> QueryPolicy {
    match ask(store, Query::QueryPolicy) {
        Reply::QueryPolicy(policy) => policy,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_vote_sets_which_queries_the_network_answers() {
    let store = founded();
    assert_eq!(queries(&store), QueryPolicy::Signed);
    let open = || Motion::Queries {
        policy: QueryPolicy::Open,
    };
    pass(&store, &[1, 2], open());
    assert_eq!(queries(&store), QueryPolicy::Open);
    let again = vote(&store, 1, open()).unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE);
    let signed = Motion::Queries {
        policy: QueryPolicy::Signed,
    };
    pass(&store, &[1, 2], signed);
    assert_eq!(queries(&store), QueryPolicy::Signed);
}

#[test]
fn a_network_founded_before_the_query_policy_answers_signed_queries_only() {
    let store = founded();
    let open = Motion::Queries {
        policy: QueryPolicy::Open,
    };
    pass(&store, &[1, 2], open);
    let held = store.borrow_mut().state.remove(b"queries".as_slice());
    assert!(held.is_some(), "the policy is the row `queries`");
    assert_eq!(queries(&store), QueryPolicy::Signed);
}

#[test]
fn a_member_enrolling_again_moves_its_address_and_keeps_its_role() {
    let store = founded();
    let moved = Op::Enroll {
        address: Some("elsewhere".into()),
        halo: halo(1),
        invite: None,
    };
    run(&store, 1, moved).unwrap();
    assert_eq!(
        held(&store, 1),
        Some(Membership {
            address: Some("elsewhere".into()),
            ..membership(1, Role::Validator)
        })
    );
}

#[test]
fn a_member_enrolling_without_an_address_is_held_without_one() {
    let store = founded();
    let undialed = Op::Enroll {
        address: None,
        halo: halo(1),
        invite: None,
    };
    run(&store, 1, undialed).unwrap();
    assert_eq!(
        held(&store, 1),
        Some(Membership {
            address: None,
            ..membership(1, Role::Validator)
        })
    );
}

#[test]
fn a_full_network_refuses_a_newcomer_and_a_key_is_32_bytes() {
    let store = found(&[1, 2], 3).unwrap();
    run(&store, 3, enroll(3, Some(invite(1, 1)))).unwrap();
    assert_eq!(
        refused(&store, 4, enroll(4, Some(invite(1, 2)))),
        code::CAPACITY
    );
    run(&store, 3, enroll(3, None)).unwrap();
    let short = store.refused(|| {
        Valset::execute(
            &store.exec(env(Origin::Signed(vec![5, 5]))),
            enroll(5, Some(invite(1, 3))),
        )
    });
    assert_eq!(short.code, code::INVALID_INPUT);
}

#[test]
fn only_a_validator_votes() {
    let store = founded();
    run(&store, 3, enroll(3, Some(invite(1, 1)))).unwrap();
    let door = Motion::Door { open: true };
    assert_eq!(
        refused(&store, 3, Op::Vote(door.clone())),
        code::UNAUTHORIZED
    );
    assert_eq!(refused(&store, 9, Op::Vote(door)), code::UNAUTHORIZED);
}

#[test]
fn a_motion_passes_at_the_quorum_of_the_current_validators() {
    let store = found(&[1, 2, 3, 4], 8).unwrap();
    let demote = Motion::Demote { key: key(4) };
    let counted = |votes| Voted::Counted { votes, needed: 3 };
    assert_eq!(vote(&store, 1, demote.clone()).unwrap(), counted(1));
    assert_eq!(vote(&store, 1, demote.clone()).unwrap(), counted(1));
    assert_eq!(vote(&store, 2, demote.clone()).unwrap(), counted(2));
    assert_eq!(held(&store, 4).unwrap().role, Role::Validator);
    assert_eq!(vote(&store, 3, demote.clone()).unwrap(), Voted::Enacted);
    assert_eq!(held(&store, 4).unwrap().role, Role::Resident);
    let again = vote(&store, 1, demote).unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE);
}

#[test]
fn a_voter_no_longer_a_validator_is_dropped_at_tally() {
    let store = found(&[1, 2, 3, 4], 8).unwrap();
    assert_eq!(
        vote(&store, 4, Motion::Remove { key: key(1) }).unwrap(),
        Voted::Counted {
            votes: 1,
            needed: 3
        }
    );
    pass(&store, &[1, 2, 3], Motion::Remove { key: key(4) });
    assert_eq!(
        vote(&store, 2, Motion::Remove { key: key(1) }).unwrap(),
        Voted::Counted {
            votes: 1,
            needed: 3
        }
    );
}

#[test]
fn a_removal_clears_the_open_motions_that_name_the_member() {
    let store = seating::network(&[1, 2, 3, 4]);
    seating::joins(&store, 5);
    vote(&store, 1, Motion::Promote { key: key(5) }).unwrap();
    vote(&store, 2, Motion::Promote { key: key(5) }).unwrap();
    pass(&store, &[1, 2, 3], Motion::Remove { key: key(5) });
    assert_eq!(held(&store, 5), None);
    run(&store, 5, enroll(5, Some(invite(1, 2)))).unwrap();
    seating::follows(&store, 5, 2, 1);
    assert_eq!(
        vote(&store, 3, Motion::Promote { key: key(5) }).unwrap(),
        Voted::Counted {
            votes: 1,
            needed: 3
        }
    );
}

#[test]
fn a_motion_on_the_wrong_role_or_a_stranger_is_refused() {
    let store = founded();
    let promote_a_validator = Op::Vote(Motion::Promote { key: key(1) });
    assert_eq!(refused(&store, 1, promote_a_validator), code::WRONG_STATE);
    run(&store, 3, enroll(3, Some(invite(1, 1)))).unwrap();
    let demote_a_resident = Op::Vote(Motion::Demote { key: key(3) });
    assert_eq!(refused(&store, 1, demote_a_resident), code::WRONG_STATE);
    let remove_a_stranger = Op::Vote(Motion::Remove { key: key(8) });
    assert_eq!(refused(&store, 1, remove_a_stranger), code::NOT_FOUND);
}

#[test]
fn the_last_validator_is_held() {
    let store = founded();
    pass(&store, &[1, 2], Motion::Demote { key: key(2) });
    assert_eq!(validators(&store), [key(1)]);
    assert_eq!(held(&store, 2).unwrap().role, Role::Resident);
    let demote = Op::Vote(Motion::Demote { key: key(1) });
    assert_eq!(refused(&store, 1, demote), code::WRONG_STATE);
    let remove = Op::Vote(Motion::Remove { key: key(1) });
    assert_eq!(refused(&store, 1, remove), code::WRONG_STATE);
    assert_eq!(refused(&store, 1, Op::Leave), code::WRONG_STATE);
    assert_eq!(validators(&store), [key(1)]);
}

#[test]
fn a_member_leaves_and_a_stranger_cannot() {
    let store = founded();
    run(&store, 3, enroll(3, Some(invite(1, 1)))).unwrap();
    run(&store, 3, Op::Leave).unwrap();
    assert_eq!(held(&store, 3), None);
    run(&store, 2, Op::Leave).unwrap();
    assert_eq!(validators(&store), [key(1)]);
    assert_eq!(refused(&store, 4, Op::Leave), code::NOT_FOUND);
}

#[test]
fn a_computer_halo_takes_out_leaves_as_by_its_own_leave_and_halo_alone_says_so() {
    let store = founded();
    run(&store, 3, enroll(3, Some(invite(1, 1)))).unwrap();
    let taken_out = |n: u8| Op::TakenOut { key: key(n) };
    let by = |role: &str, op: Op| {
        let sender = env(Origin::Program(MockHost::role(role)));
        store.attempt(|| Valset::execute(&store.exec(sender), op))
    };
    assert_eq!(refused(&store, 1, taken_out(3)), code::UNAUTHORIZED);
    let another = by(abi::role::PROGRAMS, taken_out(3)).unwrap_err();
    assert_eq!(another.code, code::UNAUTHORIZED);
    by(abi::role::HALO, taken_out(3)).unwrap();
    assert_eq!(held(&store, 3), None);
    by(abi::role::HALO, taken_out(2)).unwrap();
    assert_eq!(validators(&store), [key(1)]);
    let last = by(abi::role::HALO, taken_out(1)).unwrap_err();
    assert_eq!(last.code, code::WRONG_STATE);
    by(abi::role::HALO, taken_out(4)).expect("a key that holds no seat has none to give up");
}

#[test]
fn a_role_motion_sends_its_op_to_the_role_once_enacted_and_takes_its_refusal() {
    let store = founded();
    let op = abi::encode(&programs::Op::Cancel {
        height: 1_000,
        program: "chat".into(),
    });
    let motion = Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: op.clone(),
    };
    vote(&store, 1, motion.clone()).unwrap();
    assert!(store.take_emissions().is_empty());
    assert_eq!(vote(&store, 2, motion).unwrap(), Voted::Enacted);
    assert_eq!(carried(&store), (abi::role::PROGRAMS.to_owned(), op));
    let ctx = store.exec(env(Origin::Program(MockHost::role(abi::role::PROGRAMS))));
    let refused = ::program::Outcome::Rejected(Error::new(code::NOT_FOUND, "no such change"));
    let id = ::program::MessageId {
        program: crate::PROGRAM.into(),
        seq: 0,
    };
    assert_eq!(Valset::reply(&ctx, &id, &refused), Ok(()));
    assert!(motions(&store, 3).1.is_empty());
}

fn carried(store: &MockHost) -> (String, Vec<u8>) {
    let [sent] = store.take_emissions().try_into().unwrap();
    assert_eq!(sent.target, crate::PROGRAM);
    assert!(sent.reply);
    match abi::decode(&sent.payload).unwrap() {
        Op::Carry { role, op } => (role, op),
        other => panic!("{other:?}"),
    }
}

fn decision(store: &MockHost, motion: &Motion) -> Option<Outcome> {
    let motion = motion.clone();
    match ask(store, Query::Decision { motion }) {
        Reply::Decision(decision) => decision.map(|decision| decision.outcome),
        other => panic!("{other:?}"),
    }
}

fn answered(store: &MockHost, seq: u64, outcome: ::program::Outcome) {
    let env = ::program::Env {
        roles: MockHost::roles_with(subscriptions_trait::NAME, subscriptions::PROGRAM),
        ..env(Origin::Program(MockHost::role(abi::role::PROGRAMS)))
    };
    let id = ::program::MessageId {
        program: crate::PROGRAM.into(),
        seq,
    };
    Valset::reply(&store.exec(env), &id, &outcome).unwrap();
}

#[test]
fn a_passed_role_motion_whose_run_is_refused_is_recorded_and_announced() {
    let store = founded();
    let motion = Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: vec![1],
    };
    let refused = ::program::Outcome::Rejected(Error::new(code::NOT_FOUND, "no such change"));
    let became = Outcome::Refused {
        code: code::NOT_FOUND.into(),
        why: "no such change".into(),
    };
    assert_eq!(decision(&store, &motion), None);
    pass(&store, &[1, 2], motion.clone());
    assert_eq!(decision(&store, &motion), Some(Outcome::Sent));
    store.take_emissions();
    answered(&store, 0, refused);
    assert_eq!(decision(&store, &motion), Some(became.clone()));
    let [(target, payload)] = told_apart(&store).try_into().unwrap();
    assert_eq!(target, subscriptions::PROGRAM);
    let said = Called::opened::<subscriptions_trait::Op, _>(&payload).unwrap();
    let subscriptions_trait::Op::Announce { announced, .. } = said else {
        panic!("{said:?}");
    };
    let id = abi::hex(&crate::rules::named(
        &store.query(env(Origin::Root)),
        &motion,
    ));
    assert_eq!(announced.addresses, [format!("valset/vote/{id}")]);
    assert_eq!(
        abi::decode::<VoteEnd>(&announced.event).unwrap(),
        VoteEnd {
            role: abi::role::PROGRAMS.into(),
            op: vec![1],
            came: VoteCame::Refused {
                why: "no such change".into()
            },
        }
    );
    let ignores_it = ::program::Outcome::Rejected(Error::new(code::INVALID_INPUT, "unknown"));
    answered(&store, 0, ignores_it);
    assert_eq!(decision(&store, &motion), Some(became));
    assert!(store.take_emissions().is_empty());
}

#[test]
fn a_vote_is_taken_back_and_a_motion_no_one_votes_for_is_gone() {
    let store = found(&[1, 2, 3, 4], 8).unwrap();
    let door = || Motion::Door { open: true };
    let counted = |votes| Voted::Counted { votes, needed: 3 };
    vote(&store, 1, door()).unwrap();
    assert_eq!(vote(&store, 2, door()).unwrap(), counted(2));
    assert_eq!(refused(&store, 7, Op::Unvote(door())), code::UNAUTHORIZED);
    let unvote = |voter| {
        run(&store, voter, Op::Unvote(door())).unwrap();
        abi::decode::<Voted>(&store.take_output()).unwrap()
    };
    assert_eq!(unvote(3), counted(2), "none of its votes stands");
    assert_eq!(unvote(2), counted(1));
    assert_eq!(vote(&store, 3, door()).unwrap(), counted(2));
    assert_eq!(unvote(1), counted(1));
    assert_eq!(unvote(3), counted(0));
    assert_eq!(unvote(3), counted(0), "taken back twice is taken back once");
    assert!(motions(&store, 3).1.is_empty());
}

#[test]
fn a_motion_the_validators_left_already_passed_is_enacted_as_one_leaves() {
    let store = found(&[1, 2, 3, 4, 5], 8).unwrap();
    let door = Motion::Door { open: true };
    for voter in [1, 2, 3] {
        let counted = vote(&store, voter, door.clone()).unwrap();
        assert!(matches!(counted, Voted::Counted { needed: 4, .. }));
    }
    assert_eq!(refused(&store, 6, enroll(6, None)), code::UNAUTHORIZED);
    run(&store, 5, Op::Leave).unwrap();
    assert!(motions(&store, 3).1.is_empty());
    run(&store, 6, enroll(6, None)).unwrap();
}

#[test]
fn a_vote_goes_with_its_validators_seat_and_does_not_come_back_with_it() {
    let store = seating::network(&[1, 2, 3, 4]);
    seating::follows(&store, 4, 2, 1);
    let remove = || Motion::Remove { key: key(1) };
    vote(&store, 4, remove()).unwrap();
    pass(&store, &[1, 2, 3], Motion::Demote { key: key(4) });
    assert!(motions(&store, 3).1.is_empty());
    for voter in [1, 2, 3] {
        vote(&store, voter, Motion::Promote { key: key(4) }).unwrap();
    }
    seating::follows(&store, 4, 4, 3);
    assert!(validators(&store).contains(&key(4)));
    assert_eq!(
        vote(&store, 2, remove()).unwrap(),
        Voted::Counted {
            votes: 1,
            needed: 3
        }
    );
}

#[test]
fn a_halo_role_motion_sends_its_op_to_the_halo_once_enacted() {
    let store = founded();
    let lanes = MockHost::default();
    let founding = halo::Genesis {
        lanes: Vec::new(),
        grants: Vec::new(),
        optional: Vec::new(),
        for_owners: Vec::new(),
    };
    halo::Halo::init(
        &lanes.exec(MockHost::env(halo::PROGRAM).root()),
        &abi::encode(&founding),
    )
    .unwrap();
    store.sibling::<halo::Halo>(MockHost::role(abi::role::HALO), &lanes);
    let op = abi::encode(&halo::Op::Open {
        name: "chat".into(),
        cap: halo::Class::Member,
    });
    let motion = Motion::Role {
        role: abi::role::HALO.into(),
        op: op.clone(),
    };
    vote(&store, 1, motion.clone()).unwrap();
    assert!(store.take_emissions().is_empty());
    assert_eq!(vote(&store, 2, motion).unwrap(), Voted::Enacted);
    assert_eq!(carried(&store), (abi::role::HALO.to_owned(), op));
}

#[test]
fn a_member_registers_a_halo_address_other_members_dial_and_moves_it_alone() {
    let store = founded();
    for unregistrable in [
        "0.0.0.0:9100",
        "[::]:9100",
        "127.0.0.1:9100",
        "[::1]:9100",
        "localhost:9100",
        "node-3.example.org",
    ] {
        let enroll = Op::Enroll {
            address: None,
            halo: unregistrable.into(),
            invite: Some(invite(1, 1)),
        };
        let refusal =
            store.refused(|| Valset::execute(&store.exec(env(Origin::Signed(key(3)))), enroll));
        assert_eq!(refusal.code, code::INVALID_INPUT, "{unregistrable}");
        assert!(refusal.message.starts_with("halo: "), "{refusal:?}");
        let moved = Op::SetHalo {
            halo: unregistrable.into(),
        };
        assert_eq!(refused(&store, 1, moved), code::INVALID_INPUT);
    }
    assert_eq!(held(&store, 3), None);

    let moved = Op::SetHalo {
        halo: "203.0.113.7:9100".into(),
    };
    run(&store, 1, moved.clone()).unwrap();
    assert_eq!(
        held(&store, 1),
        Some(Membership {
            halo: "203.0.113.7:9100".into(),
            ..membership(1, Role::Validator)
        })
    );
    assert_eq!(refused(&store, 7, moved), code::NOT_FOUND);
}

fn halo_cleared(store: &MockHost) -> Vec<Vec<u8>> {
    match ask(store, Query::HaloCleared) {
        Reply::HaloCleared(cleared) => {
            let all = whole::computers(&whole::now(store), WhichComputers::All).into_iter();
            let unreached = all.filter(|computer| computer.halo.is_empty());
            let named: Vec<Vec<u8>> = unreached.map(|computer| computer.key).collect();
            assert_eq!(named, cleared);
            cleared
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn only_explicit_member_action_clears_a_registered_direct_halo() {
    let store = founded();
    assert!(halo_cleared(&store).is_empty());
    run(&store, 1, Op::SetHalo { halo: halo(1) }).unwrap();
    assert!(halo_cleared(&store).is_empty());
    assert_eq!(refused(&store, 7, Op::ClearHalo), code::NOT_FOUND);
    run(&store, 2, Op::ClearHalo).unwrap();
    run(&store, 1, Op::ClearHalo).unwrap();
    run(&store, 1, Op::ClearHalo).unwrap();
    assert_eq!(halo_cleared(&store), [key(1), key(2)]);
    assert_eq!(held(&store, 1), Some(membership(1, Role::Validator)));
    run(&store, 1, Op::SetHalo { halo: halo(1) }).unwrap();
    assert_eq!(halo_cleared(&store), [key(2)]);
    run(&store, 2, enroll(2, None)).unwrap();
    assert!(halo_cleared(&store).is_empty());
}

#[test]
fn a_computer_behind_a_router_enrolls_with_no_halo_address() {
    let store = founded();
    let behind_a_router = |nonce| Op::Enroll {
        address: None,
        halo: String::new(),
        invite: Some(invite(1, nonce)),
    };
    run(&store, 3, behind_a_router(1)).unwrap();
    let held = held(&store, 3).unwrap();
    assert_eq!((held.role, held.halo.as_str()), (Role::Resident, ""));
    assert_eq!(halo_cleared(&store), [key(3)]);
    run(&store, 3, enroll(3, None)).unwrap();
    assert!(halo_cleared(&store).is_empty());
    run(&store, 3, behind_a_router(2)).unwrap();
    assert_eq!(halo_cleared(&store), [key(3)]);
    let misspelled = Op::Enroll {
        address: None,
        halo: "nowhere".into(),
        invite: None,
    };
    assert_eq!(refused(&store, 3, misspelled), code::INVALID_INPUT);
}

#[test]
fn leaving_or_removal_erases_a_members_explicit_halo_choice() {
    let store = founded();
    run(&store, 3, enroll(3, Some(invite(1, 1)))).unwrap();
    run(&store, 3, Op::ClearHalo).unwrap();
    run(&store, 3, Op::Leave).unwrap();
    assert!(halo_cleared(&store).is_empty());
    run(&store, 3, enroll(3, Some(invite(1, 2)))).unwrap();
    assert!(halo_cleared(&store).is_empty());
    run(&store, 3, Op::ClearHalo).unwrap();
    pass(&store, &[1, 2], Motion::Remove { key: key(3) });
    assert_eq!(held(&store, 3), None);
    assert!(halo_cleared(&store).is_empty());
}

#[test]
fn halo_cleared_uses_the_existing_current_core_role_codec() {
    assert_eq!(
        abi::encode(&Query::HaloCleared),
        abi::encode(&valset_contract::Query::HaloCleared)
    );
    assert_eq!(
        abi::encode(&Reply::HaloCleared(vec![key(1)])),
        abi::encode(&valset_contract::Reply::HaloCleared(vec![key(1)]))
    );
}

#[test]
fn memberships_page_in_key_order_at_the_answering_height() {
    let store = founded();
    run(&store, 3, enroll(3, Some(invite(1, 1)))).unwrap();
    let Reply::Memberships(first) = ask(
        &store,
        Query::Memberships {
            page: PageRequest::first(2),
        },
    ) else {
        panic!()
    };
    assert_eq!(first.height, 3);
    assert_eq!(
        first.items.iter().map(|m| m.key[0]).collect::<Vec<_>>(),
        [1, 2]
    );
    let Reply::Memberships(rest) = ask(
        &store,
        Query::Memberships {
            page: PageRequest::resume(first.next, 2),
        },
    ) else {
        panic!()
    };
    assert_eq!(rest.items, [membership(3, Role::Resident)]);
    assert_eq!(rest.next, None);
}

const ADA: AccountNumber = 10;
const BOB: AccountNumber = 14;

fn profile(number: AccountNumber, kind: Kind) -> Profile {
    Profile {
        number,
        name: format!("account {number}"),
        kind,
    }
}

fn agent(number: AccountNumber, standing: Standing) -> Profile {
    profile(
        number,
        Kind::Program {
            script: None,
            manager: ADA,
            category: Category::Agent,
            standing,
        },
    )
}

fn roster(held: &[(u8, AccountNumber)], agents: Vec<Profile>) -> Roster {
    let mut roster = Roster::from(agents);
    for user in [ADA, BOB] {
        roster.profiles.insert(user, profile(user, Kind::User));
    }
    roster.keys.insert(key(20), ADA);
    roster.keys.insert(key(21), BOB);
    for (n, account) in held {
        roster.keys.insert(key(*n), *account);
    }
    roster
}

fn delegated() -> MockHost {
    let store = found(&[1, 2, 3, 4], 8).unwrap();
    store.identity(roster(&[(1, 11)], vec![agent(11, Standing::Active)]));
    store
}

fn device(store: &MockHost, n: u8, account: AccountNumber, motion: Motion) -> Result<Voted, Error> {
    let frame = Env {
        sender: Some(Principal::Account(account)),
        ..env(Origin::Signed(key(n)))
    };
    store.attempt(|| Valset::execute(&store.exec(frame), Op::Vote(motion)))?;
    Ok(abi::decode(&store.take_output()).unwrap())
}

fn voices(store: &MockHost, n: u8) -> Vec<Vec<u8>> {
    match ask(store, Query::Voices { key: key(n) }) {
        Reply::Voices(voices) => voices,
        other => panic!("{other:?}"),
    }
}

fn motions(store: &MockHost, height: u64) -> (u64, Vec<Waiting>) {
    let at = Env {
        height,
        ..env(Origin::Root)
    };
    let query = Query::Waiting {
        page: PageRequest::first(16),
    };
    match Valset::query(&store.query(at), query).unwrap() {
        Reply::Waiting { needed, page } => {
            let rows = page.items.iter().map(|row| row.read().unwrap());
            let rows: Vec<Waiting> = rows.collect();
            let open = whole::votes(&whole::on(store, height), WhichVotes::Open);
            let voted = open.1.into_iter().map(|vote| Waiting {
                motion: vote.motion.unwrap(),
                voters: vote.voters,
                from: Later(vote.from),
            });
            let voted: Vec<Waiting> = voted.take(rows.len()).collect();
            assert_eq!((open.0, &voted), (needed, &rows));
            (needed, rows)
        }
        other => panic!("{other:?}"),
    }
}

fn counted(votes: u64) -> Voted {
    Voted::Counted { votes, needed: 3 }
}

fn programs_role(op: &programs::Op) -> Motion {
    Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(op),
    }
}

fn schedule(height: u64) -> Motion {
    let op = programs::Op::ScheduleOver {
        scheduled: Scheduled {
            height,
            change: Change::Remove("chat".into()),
        },
        expected: None,
    };
    programs_role(&op)
}

#[test]
fn a_validator_votes_as_itself_where_identity_answers_nothing() {
    let store = founded();
    let open = Motion::Door { open: true };
    let one = Voted::Counted {
        votes: 1,
        needed: 2,
    };
    assert_eq!(vote(&store, 1, open.clone()).unwrap(), one);
    assert_eq!(vote(&store, 2, open).unwrap(), Voted::Enacted);
    assert_eq!(voices(&store, 1), [key(1)]);
}

#[test]
fn a_validators_key_votes_where_identity_says_whose_it_is_and_nothing_of_guards() {
    let store = found(&[1, 2, 3, 4], 8).unwrap();
    let people = roster(&[(1, 11)], vec![agent(11, Standing::Active)]);
    store.borrow_mut().siblings.insert(
        MockHost::role(abi::role::IDENTITY),
        Box::new(move |_, request| match abi::decode(request) {
            Ok(identity_role::Query::Guards { .. }) => Err(Error::new(
                code::WRONG_STATE,
                "its rows of guards don't read",
            )),
            _ => identity_role::mock::identity_role(&people, request),
        }),
    );
    let open = Motion::Door { open: true };
    let anothers = device(&store, 20, ADA, open.clone()).unwrap_err();
    assert_eq!(anothers.code, code::WRONG_STATE);
    assert_eq!(device(&store, 1, 11, open).unwrap(), counted(1));
}

#[test]
fn a_managers_device_votes_for_the_validator_on_its_active_agent() {
    let store = delegated();
    let open = Motion::Door { open: true };
    assert_eq!(device(&store, 20, ADA, open.clone()).unwrap(), counted(1));
    let (_, pending) = motions(&store, 3);
    assert_eq!(pending[0].voters, [key(1)]);
    vote(&store, 2, open.clone()).unwrap();
    assert_eq!(vote(&store, 3, open).unwrap(), Voted::Enacted);
}

#[test]
fn a_suspended_agent_adds_no_voice_and_any_other_refusal_fails_the_vote() {
    let store = found(&[1, 2, 3, 4], 8).unwrap();
    store.identity(roster(&[(1, 11)], vec![agent(11, Standing::Suspended)]));
    let open = Motion::Door { open: true };
    let alone = device(&store, 20, ADA, open.clone()).unwrap_err();
    assert_eq!(alone.code, code::UNAUTHORIZED);
    let agents = vec![agent(11, Standing::Active), agent(12, Standing::Suspended)];
    store.identity(roster(&[(1, 11), (2, 12)], agents));
    assert_eq!(device(&store, 20, ADA, open.clone()).unwrap(), counted(1));
    assert_eq!(voices(&store, 20), [key(1)]);
    store.borrow_mut().siblings.insert(
        MockHost::role(abi::role::IDENTITY),
        Box::new(|_, _| Err(Error::new(code::UNSUPPORTED, "not answered here"))),
    );
    let misbound = device(&store, 20, ADA, open).unwrap_err();
    assert_eq!(misbound.code, code::UNSUPPORTED);
}

#[test]
fn a_stranger_is_refused_and_whoever_holds_a_node_key_votes_for_it_from_any_device() {
    let store = found(&[1, 2, 3, 4], 8).unwrap();
    store.identity(roster(&[(2, ADA)], vec![]));
    let open = Motion::Door { open: true };
    let bob = device(&store, 21, BOB, open.clone()).unwrap_err();
    assert_eq!(bob.code, code::UNAUTHORIZED);
    assert_eq!(device(&store, 20, ADA, open.clone()).unwrap(), counted(1));
    assert_eq!(device(&store, 2, ADA, open).unwrap(), counted(1));
    assert_eq!(voices(&store, 2), [key(2)]);
    assert_eq!(voices(&store, 20), [key(2)]);
}

#[test]
fn whoever_manages_a_validators_active_agent_or_holds_its_key_is_asked_for_its_vote_and_casts_it() {
    let store = found(&[1, 2, 3, 4], 8).unwrap();
    let agents = vec![agent(11, Standing::Active), agent(12, Standing::Suspended)];
    store.identity(roster(&[(1, 11), (2, 12), (3, BOB)], agents));
    store.sibling::<Valset>("third-party-valset", &store);
    let mut bound = env(Origin::Root);
    bound.roles = MockHost::roles_with(abi::role::VALIDATORS, "third-party-valset");
    let voters = validators_role::voters(&store.query(bound)).unwrap();
    let votes: Vec<_> = voters.iter().map(|voter| voter.votes).collect();
    assert_eq!(votes, [Some(ADA), None, Some(BOB), None]);
    assert_eq!(voices(&store, 20), [key(1)]);
    assert_eq!(voices(&store, 21), [key(3)]);
}

#[test]
fn one_frame_casts_every_voice_and_a_validator_counts_once() {
    let store = found(&[1, 2, 3, 4], 8).unwrap();
    let agents = vec![agent(11, Standing::Active), agent(12, Standing::Active)];
    store.identity(roster(&[(1, 11), (2, 12)], agents));
    let open = Motion::Door { open: true };
    assert_eq!(device(&store, 20, ADA, open.clone()).unwrap(), counted(2));
    assert_eq!(vote(&store, 1, open.clone()).unwrap(), counted(2));
    assert_eq!(device(&store, 20, ADA, open.clone()).unwrap(), counted(2));
    assert_eq!(vote(&store, 3, open).unwrap(), Voted::Enacted);
}

#[test]
fn a_key_taken_off_the_agent_casts_no_new_votes_and_its_votes_stand() {
    let store = delegated();
    let open = Motion::Door { open: true };
    assert_eq!(device(&store, 20, ADA, open.clone()).unwrap(), counted(1));
    store.identity(roster(&[], vec![agent(11, Standing::Active)]));
    let gone = device(&store, 20, ADA, open.clone()).unwrap_err();
    assert_eq!(gone.code, code::UNAUTHORIZED);
    assert!(voices(&store, 20).is_empty());
    assert_eq!(vote(&store, 2, open).unwrap(), counted(2));
}

fn cancel(height: u64) -> Motion {
    let op = programs::Op::Cancel {
        height,
        program: "chat".into(),
    };
    programs_role(&op)
}

#[test]
fn a_role_motion_is_counted_unread_and_refused_only_for_an_unbound_role() {
    let store = delegated();
    assert_eq!(vote(&store, 1, schedule(2)).unwrap(), counted(1));
    assert_eq!(vote(&store, 1, cancel(1)).unwrap(), counted(1));
    let bad = programs_role(&programs::Op::ScheduleOver {
        scheduled: Scheduled {
            height: 9,
            change: Change::Remove("valset".into()),
        },
        expected: None,
    });
    assert_eq!(vote(&store, 1, bad).unwrap(), counted(1));
    let garbage = Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: b"not an op".to_vec(),
    };
    assert_eq!(vote(&store, 1, garbage).unwrap(), counted(1));
    assert_eq!(motions(&store, 3).1.len(), 4);
    let unbound = Motion::Role {
        role: "ledger".into(),
        op: Vec::new(),
    };
    assert_eq!(
        refused(&store, 1, Op::Vote(unbound.clone())),
        code::UNSUPPORTED
    );
    let unread = device(&store, 20, ADA, unbound).unwrap_err();
    assert_eq!(unread.code, code::UNSUPPORTED);
}

#[test]
fn an_identity_that_refuses_to_say_who_holds_a_key_fails_the_vote() {
    let store = found(&[1, 2, 3, 4], 8).unwrap();
    let roster = roster(&[(1, 11)], vec![agent(11, Standing::Active)]);
    store.borrow_mut().siblings.insert(
        MockHost::role(abi::role::IDENTITY),
        Box::new(move |_, request| match abi::decode(request) {
            Ok(identity_role::Query::Who { .. }) => {
                Err(Error::new(code::UNSUPPORTED, "nobody is known here"))
            }
            _ => identity_role::mock::identity_role(&roster, request),
        }),
    );
    let open = Motion::Door { open: true };
    let refused = device(&store, 20, ADA, open).unwrap_err();
    assert_eq!(refused.code, code::UNSUPPORTED);
    assert!(motions(&store, 3).1.is_empty());
}

#[test]
fn a_page_of_motions_cut_short_resumes_past_what_it_answered() {
    let store = delegated();
    for height in [4, 5, 9] {
        vote(&store, 1, cancel(height)).unwrap();
    }
    let at = Env {
        height: 3,
        ..env(Origin::Root)
    };
    let first = Query::Motions {
        page: PageRequest::first(2),
    };
    let Reply::Motions { page, .. } = Valset::query(&store.query(at.clone()), first).unwrap()
    else {
        panic!()
    };
    assert_eq!(page.items.len(), 2);
    let rest = Query::Motions {
        page: PageRequest {
            after: page.next,
            limit: Some(2),
        },
    };
    let Reply::Motions { page, .. } = Valset::query(&store.query(at), rest).unwrap() else {
        panic!()
    };
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.next, None);
}

#[test]
fn motions_list_what_vote_stored_and_voices_are_the_set_vote_uses() {
    let store = delegated();
    let open = Motion::Door { open: true };
    device(&store, 20, ADA, open.clone()).unwrap();
    vote(&store, 4, open.clone()).unwrap();
    vote(&store, 2, schedule(5)).unwrap();
    let (needed, pending) = motions(&store, 3);
    assert_eq!(needed, 3);
    assert_eq!(
        pending,
        [
            Waiting {
                motion: Open::of(&open),
                voters: vec![key(1), key(4)],
                from: Later(None),
            },
            Waiting {
                motion: Open::of(&schedule(5)),
                voters: vec![key(2)],
                from: Later(None),
            },
        ]
    );
    assert_eq!(motions(&store, 9).1.len(), 2);
    pass(&store, &[1, 2, 3], Motion::Remove { key: key(4) });
    let (needed, pending) = motions(&store, 3);
    assert_eq!(needed, 3);
    assert_eq!(pending[0].voters, [key(1)]);
    assert_eq!(voices(&store, 20), [key(1)]);
    assert_eq!(voices(&store, 1), [key(1)]);
    assert!(voices(&store, 21).is_empty());
}

#[test]
fn a_vote_on_a_roles_op_carries_it_for_the_program_that_runs_it_to_say() {
    let close = abi::encode(&halo::Op::Close {
        name: "chat".into(),
    });
    for (role, op) in [
        (abi::role::HALO, close),
        (abi::role::PROGRAMS, b"no op of any".to_vec()),
    ] {
        let described = crate::describe(&Op::Vote(Motion::Role {
            role: role.into(),
            op: op.clone(),
        }));
        assert_eq!(described.title, "Approve");
        let to = describe::To::Role(role.into());
        assert_eq!(
            described.fields,
            [describe::field("op", describe::Value::Op { to, op })]
        );
    }
}

#[test]
fn two_votes_for_a_core_are_told_apart_by_their_binaries() {
    use crate::protocol::{Binary, Platform};
    let binary = |byte| Binary {
        blob: abi::BlobId::Sha256([byte; 32]),
        len: 3,
    };
    let fields = |node| {
        let platforms = vec![Platform {
            name: "linux-x86_64".into(),
            node: binary(node),
            halo: binary(2),
        }];
        let vote = Op::Vote(Motion::CoreUpdate(crate::Open::of(&crate::CoreUpdate {
            previous: 4,
            platforms,
            source: crate::Later(None),
        })));
        crate::describe(&vote).fields
    };
    let hash = |byte| describe::Value::Hash(vec![byte; 32]);
    assert_eq!(
        fields(1),
        [
            describe::field("previous decision", describe::Value::count(4)),
            describe::field("linux-x86_64 node", hash(1)),
            describe::field("linux-x86_64 halo", hash(2)),
        ]
    );
    assert_ne!(fields(1), fields(3));
}

#[test]
fn a_vote_reads_in_the_words_of_the_program_its_role_is_bound_to() {
    let vote = |role: &str, op: Vec<u8>| {
        let role = role.into();
        crate::describe(&Op::Vote(Motion::Role { role, op }))
    };
    let close = halo::Op::Close {
        name: "chat".into(),
    };
    let said = halo::describe(&close);
    let read = vote(abi::role::HALO, abi::encode(&close)).unfolded(Some(said.clone()));
    assert_eq!(read.title, "Approve · Close lane · chat");
    assert_eq!(read.fields, said.fields);
    let read = crate::describe(&Op::Unvote(Motion::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(&close),
    }));
    let read = read.unfolded(Some(said.clone()));
    assert_eq!(read.title, "Take back the approval · Close lane · chat");
    assert_eq!(read.fields, said.fields);
    let read = vote(abi::role::EGRESS, vec![1]).unfolded(None);
    assert_eq!(read.title, "Approve · egress");
    let bytes = describe::Value::bytes(&[1]);
    assert_eq!(read.fields, [describe::field("op", bytes)]);
    let taken_back = crate::describe(&Op::Unvote(Motion::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(&close),
    }));
    let read = taken_back.unfolded(Some(said.clone()));
    assert_eq!(read.title, "Take back the approval · Close lane · chat");
    assert_eq!(read.fields, said.fields);
}

#[test]
fn a_vote_on_who_reads_says_who_may_and_not_how_a_query_is_answered() {
    let said = [
        (
            QueryPolicy::Signed,
            "Approve · let anyone with a key read this network",
        ),
        (
            QueryPolicy::Open,
            "Approve · let anyone read this network, without a key too",
        ),
        (
            QueryPolicy::Closed,
            "Approve · let only the people here read this network",
        ),
    ];
    for (policy, title) in said {
        let vote = Op::Vote(Motion::Queries { policy });
        assert_eq!(crate::describe(&vote).title, title);
    }
}

#[test]
fn each_members_node_says_what_it_runs_and_the_row_leaves_with_the_member() {
    use abi::carrier::{self, valset};
    let store = founded();
    let told = |commit: u8| {
        crate::Open::of(&crate::Runs {
            commit: Some(abi::BlobId::Sha1([commit; 20])),
            core: Some(abi::BlobId::Sha256([7; 32])),
            protocol: 3,
            leaves: crate::Later(None),
            went_back: crate::Later(None),
            starts_again: crate::Later(false),
            caught_up: crate::Later(None),
            keeps_logs: crate::Later(false),
            in_app: crate::Later(false),
            reads_given: crate::Later(false),
        })
    };
    let newer = |commit: u8| {
        let mut bytes = told(commit).into_bytes();
        bytes.push(1);
        crate::Open::<crate::Runs>::carried(bytes)
    };
    let say = |member: u8, runs: crate::Open<crate::Runs>| {
        let act = carrier::Act::Valset(valset::Act::Runs(runs));
        let env = env(Origin::Signed(key(member)));
        store.attempt(|| Valset::carrier(&store.exec(env), act))
    };
    say(1, told(1)).unwrap();
    say(1, newer(2)).unwrap();
    say(2, told(1)).unwrap();
    assert!(say(3, told(1)).is_err());
    assert!(say(2, crate::Open::carried(vec![9])).is_err());
    let mut too_long = told(1).into_bytes();
    too_long.resize(crate::Runs::BYTES + 1, 1);
    assert!(say(2, crate::Open::carried(too_long)).is_err());
    let running = || match ask(
        &store,
        Query::Running {
            page: PageRequest::default(),
        },
    ) {
        Reply::Running(page) => page.items,
        other => panic!("{other:?}"),
    };
    let row = |n: u8, runs| crate::Running { key: key(n), runs };
    assert_eq!(running(), vec![row(1, newer(2)), row(2, told(1))]);
    let read = carrier::Read::Valset(valset::Read::Runs { key: key(1) });
    assert_eq!(
        Valset::read(&store.query(env(Origin::Root)), read).unwrap(),
        carrier::Answer::Valset(valset::Answer::Runs(Some(newer(2))))
    );
    run(&store, 2, Op::Leave).unwrap();
    assert_eq!(running(), vec![row(1, newer(2))]);
}

#[test]
fn a_node_enrolls_and_reads_the_set_as_carrier_entries() {
    use abi::carrier::{self, valset};
    let store = founded();
    let act = carrier::Act::Valset(valset::Act::Enroll {
        address: Some("node-3".to_owned()),
        halo: halo(3),
        invite: Some(invite(1, 7)),
    });
    let node = || env(Origin::Signed(key(3)));
    assert!(
        Valset::carrier_access(&store.query(node()), &act)
            .unwrap()
            .is_empty()
    );
    store
        .attempt(|| Valset::carrier(&store.exec(node()), act))
        .unwrap();
    assert_eq!(held(&store, 3), Some(membership(3, Role::Resident)));
    let read =
        |read| Valset::read(&store.query(env(Origin::Root)), carrier::Read::Valset(read)).unwrap();
    let answer = carrier::Answer::Valset;
    assert_eq!(
        read(valset::Read::Members),
        answer(valset::Answer::Members(vec![
            member(1),
            member(2),
            member(3)
        ]))
    );
    assert_eq!(
        read(valset::Read::Validators),
        answer(valset::Answer::Validators(vec![key(1), key(2)]))
    );
    assert_eq!(
        read(valset::Read::QueryPolicy),
        answer(valset::Answer::QueryPolicy(QueryPolicy::Signed))
    );
    assert_eq!(
        read(valset::Read::HaloCleared),
        answer(valset::Answer::HaloCleared(Vec::new()))
    );
}
