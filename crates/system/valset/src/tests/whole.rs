//! The role's own questions answer what the older ones do: whichever test asks an older one holds the
//! newer to it by a helper here. What only the newer say is tested below.
use identity_role::mock::HostIdentity as _;

use super::asked::{ADAS, BOBS, NOTE, asks, core, network, opens, request, sends};
use super::*;
use crate::{Computer, Request, Settings, VoteStands, Voter};

/// Asks the program as a test of its own does, on a host or on a chain.
pub(super) type Asks<'a> = &'a dyn Fn(Query) -> Reply;

pub(super) fn on(store: &MockHost, height: u64) -> impl Fn(Query) -> Reply {
    move |query| {
        let at = Env {
            height,
            ..env(Origin::Root)
        };
        Valset::query(&store.query(at), query).unwrap()
    }
}

/// At the block `ask` asks in.
pub(super) fn now(store: &MockHost) -> impl Fn(Query) -> Reply {
    on(store, env(Origin::Root).height)
}

pub(super) fn on_the(chain: &::program::MockChain) -> impl Fn(Query) -> Reply {
    move |query| chain.query(crate::PROGRAM, &query).unwrap()
}

pub(super) fn computers(ask: Asks, of: WhichComputers) -> Vec<Computer> {
    let page = PageRequest::every();
    match ask(Query::Computers { of, page }) {
        Reply::Computers(rows) => rows.items.iter().map(|row| row.read().unwrap()).collect(),
        other => panic!("{other:?}"),
    }
}

pub(super) fn keys(ask: Asks, of: WhichComputers) -> Vec<Vec<u8>> {
    computers(ask, of)
        .into_iter()
        .map(|computer| computer.key)
        .collect()
}

pub(super) fn votes(ask: Asks, of: WhichVotes) -> (u64, Vec<VoteStands>) {
    let page = PageRequest::every();
    match ask(Query::Votes { of, page }) {
        Reply::Votes { needed, page } => {
            let rows = page.items.iter().map(|row| row.read().unwrap());
            (needed, rows.collect())
        }
        other => panic!("{other:?}"),
    }
}

pub(super) fn runs_by(ask: Asks, at_height: Option<u64>) -> Settings {
    match ask(Query::Settings { at_height }) {
        Reply::Settings(settings) => settings.read().unwrap(),
        other => panic!("{other:?}"),
    }
}

fn voters(store: &MockHost) -> Vec<Voter> {
    match ask(store, Query::Voters) {
        Reply::Voters(voters) => voters.iter().map(|voter| voter.read().unwrap()).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_ask_stands_among_the_open_votes_until_it_passed_and_then_among_those_that_did() {
    let chain = network();
    let ask = on_the(&chain);
    let motion = opens();
    asks(&chain, &motion);
    let asked = |waits_on: &[AccountNumber]| {
        Some(Request {
            by: ADA,
            note: NOTE.into(),
            waits_on: waits_on.to_vec(),
            declined: Vec::new(),
        })
    };
    let (needed, open) = votes(&ask, WhichVotes::Open);
    let [vote] = open.try_into().unwrap();
    assert_eq!(needed, 3);
    assert_eq!(vote.motion, Some(Open::of(&motion)));
    assert_eq!((vote.voters, vote.asked), (vec![], asked(&[ADA, BOB])));
    assert_eq!((vote.from, vote.passed), (None, None));
    sends(&chain, ADAS, &Op::Vote(motion.clone())).unwrap();
    let (_, open) = votes(&ask, WhichVotes::Open);
    let [vote] = open.try_into().unwrap();
    assert_eq!((vote.voters, vote.asked), (vec![key(1)], asked(&[BOB])));
    sends(&chain, BOBS, &Op::Vote(motion.clone())).unwrap();
    assert_eq!(votes(&ask, WhichVotes::Open).1, []);
    let (_, passed) = votes(&ask, WhichVotes::Passed);
    let (_, by_id) = votes(&ask, WhichVotes::These(vec![vec![0; 32], vote.id]));
    assert_eq!(by_id, passed, "one nobody voted for has no row");
    let [vote] = passed.try_into().unwrap();
    assert_eq!(vote.motion, Some(Open::of(&motion)));
    assert_eq!((vote.voters, vote.asked), (vec![], None));
    let came = vote.passed.unwrap();
    assert_eq!(came.asked_by, Some(ADA));
    assert_eq!(came.decision.outcome, Outcome::Applied);
    assert_eq!(came.left_out, Vec::<String>::new());
}

#[test]
fn an_ask_of_a_program_built_before_propose_is_the_same_ask() {
    let note = || NOTE.to_owned();
    let page = "duck://net-01010101/@ducktape-industries/pages/7";
    let older = [
        Op::Ask {
            motion: opens(),
            note: note(),
        },
        Op::AskFrom {
            motion: opens(),
            note: note(),
            from: page.into(),
        },
    ];
    let newer = [None, Some(page.to_owned())].map(|from| Op::Propose {
        motion: opens(),
        note: note(),
        from,
    });
    for (older, newer) in older.iter().zip(&newer) {
        let [was, is] = [older, newer].map(|op| {
            let chain = network();
            sends(&chain, ADAS, op).unwrap();
            let requests = [ADA, BOB].map(|signer| request(&chain, signer).target);
            (votes(&on_the(&chain), WhichVotes::Open), requests)
        });
        assert_eq!(was, is);
    }
}

#[test]
fn a_core_that_passed_stands_in_the_settings_with_how_far_it_is_taken_up() {
    let chain = network();
    let ask = on_the(&chain);
    let motion = core(&chain, 1);
    for voter in [ADAS, BOBS] {
        sends(&chain, voter, &Op::Vote(motion.clone())).unwrap();
    }
    let settings = runs_by(&ask, None);
    assert!(settings.core.is_some());
    assert!(settings.turns.is_some());
    let version = settings.protocol.unwrap().version;
    assert_eq!(ask(Query::Core { version }), Reply::Core(settings.core));
    assert_eq!(ask(Query::Turns), Reply::Turns(settings.turns));
    let decided = Reply::Decisions(settings.decisions.unwrap());
    assert_eq!(ask(Query::Decisions), decided);
    assert_eq!(
        ask(Query::ProtocolStart),
        Reply::ProtocolStart(settings.start)
    );
}

#[test]
fn a_computer_that_stopped_is_named_with_nobody_to_vote_for_it() {
    let store = found(&[1, 2, 3], 8).unwrap();
    let agents = vec![agent(11, Standing::Active), agent(12, Standing::Suspended)];
    store.identity(roster(&[(1, 11), (2, 12)], agents));
    let of = |n, computer, votes| Voter {
        key: key(n),
        computer,
        votes,
    };
    let each = [
        of(1, Some(11), Some(ADA)),
        of(2, Some(12), None),
        of(3, None, None),
    ];
    assert_eq!(voters(&store), each);
}

#[test]
fn a_key_that_is_no_computer_has_no_row() {
    let store = founded();
    let ask = now(&store);
    let these = WhichComputers::These(vec![key(9), key(1)]);
    let [first] = computers(&ask, these).try_into().unwrap();
    assert_eq!(first.key, key(1));
    assert_eq!(first.role, Some(Role::Validator));
    assert_eq!(first.halo, halo(1));
    assert!(first.signs);
    assert_eq!((first.runs, first.seating), (None, None));
}
