// A network that answers its own accounts and computers alone: which rules take the vote, what it
// shuts, and what the queries that older readers ask leave out.
use super::settings::{founding, genesis, named};
use super::*;
use abi::version::Version;

const CLOSED: u64 = Version::Closed as u64;

fn founded_on(protocol: u64) -> MockHost {
    let store = reads_invites();
    let params = abi::encode(&(
        genesis(&[1, 2]),
        founding(protocol),
        named(Some(crate::Limits::default())),
    ));
    Valset::init(&store.exec(env(Origin::Root)), &params).unwrap();
    store
}

fn answers(policy: QueryPolicy) -> Motion {
    Motion::Queries { policy }
}

fn is_open(store: &MockHost) -> bool {
    match ask(store, Query::Door) {
        Reply::Door { open } => open,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_network_is_closed_only_under_rules_every_node_of_it_enforces() {
    let store = founded_on(CLOSED - 1);
    let refused = vote(&store, 1, answers(QueryPolicy::Closed)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    pass(&store, &[1, 2], answers(QueryPolicy::Open));

    let store = founded_on(CLOSED);
    pass(&store, &[1, 2], answers(QueryPolicy::Closed));
    assert_eq!(queries(&store), QueryPolicy::Closed);
}

#[test]
fn closing_a_network_shuts_its_door_and_an_invite_is_the_way_in_until_it_answers_anyone() {
    let store = founded_on(CLOSED);
    let opens = || Motion::Door { open: true };
    pass(&store, &[1, 2], opens());
    pass(&store, &[1, 2], answers(QueryPolicy::Closed));
    assert!(!is_open(&store));
    assert_eq!(refused(&store, 3, enroll(3, None)), code::UNAUTHORIZED);
    run(&store, 3, enroll(3, Some(invite(1, 7)))).unwrap();
    let refused = vote(&store, 1, opens()).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);

    pass(&store, &[1, 2], answers(QueryPolicy::Signed));
    assert!(!is_open(&store), "it opens by a vote of its own");
    pass(&store, &[1, 2], opens());
    assert!(is_open(&store));
}

#[test]
fn a_vote_to_close_stands_in_waiting_and_in_no_answer_an_older_reader_decodes_whole() {
    let store = founded_on(CLOSED);
    vote(&store, 1, answers(QueryPolicy::Closed)).unwrap();
    vote(&store, 2, answers(QueryPolicy::Open)).unwrap();
    let (_, waiting) = motions(&store, 3);
    let waiting: Vec<Motion> = waiting
        .into_iter()
        .map(|row| row.motion.read().unwrap())
        .collect();
    assert_eq!(
        waiting,
        [answers(QueryPolicy::Open), answers(QueryPolicy::Closed)]
    );
    let page = PageRequest::first(16);
    let Reply::Motions { page, .. } = ask(&store, Query::Motions { page }) else {
        panic!("Motions answers its motions");
    };
    assert_eq!(page.items.len(), 1);
    let page = PageRequest::first(16);
    let Reply::Motions { page, .. } = ask(&store, Query::Ballots { page }) else {
        panic!("Ballots answers as Motions does");
    };
    assert_eq!(page.items.len(), 1);
}

#[test]
fn a_closed_network_lets_a_stranger_ask_nothing_that_says_where_a_computer_is() {
    let for_anyone = <Valset as ::program::Program>::anyone();
    assert_eq!(for_anyone.queries, ["Validators", "QueryPolicy", "Door"]);
    assert!(for_anyone.rows.is_empty());
}
