//! Which halos speak for this network: named and running, both, at the moment they speak.
use halo_role::Capability;

use super::*;
use crate::state::NAMED;

const FIRST: u8 = 0x0e;
const SECOND: u8 = 0x0f;

fn standing(chain: &MockChain, node: u8) -> Result<Vec<u8>, Error> {
    let op = Op::Stuck {
        link: LINK,
        way: Way::Writing,
        why: None,
    };
    submit(chain, &[node; 32], &op)
}

fn proven(chain: &MockChain) -> Vec<Relay> {
    let row = raw(chain, &halos_key()).expect("the Halos row is written");
    abi::decode(&row).unwrap()
}

fn stuck(chain: &MockChain, node: u8, way: Way, why: Option<&str>) {
    let op = Op::Stuck {
        link: LINK,
        way,
        why: why.map(str::to_owned),
    };
    submit(chain, &[node; 32], &op).unwrap();
}

fn hosts(chain: &MockChain, after: Option<Vec<u8>>, limit: u32) -> (Vec<Host>, Option<Vec<u8>>) {
    let asked = Query::Hosts {
        after,
        limit: Some(limit),
    };
    ask(chain, &asked, |reply| match reply {
        Reply::Hosts { hosts, next } => Some((hosts, next)),
        _ => None,
    })
}

fn host(key: u8, named: bool, runs: bool) -> Host {
    Host {
        key: vec![key; 32],
        named,
        runs,
    }
}

fn why(chain: &MockChain) -> Option<String> {
    link_of(chain, LINK).expect("the link is open").refused
}

fn linked() -> MockChain {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    chain
}

#[test]
fn a_named_halo_speaks_from_its_placement_to_the_end_of_it() {
    let chain = linked();
    rig::place(&chain, &[FIRST; 32]);
    name(&chain, &[FIRST, SECOND]);
    standing(&chain, FIRST).unwrap();
    assert_eq!(code_of(standing(&chain, SECOND)), code::UNAUTHORIZED);
    rig::place(&chain, &[SECOND; 32]);
    standing(&chain, SECOND).unwrap();
    rig::unplace(&chain, &[FIRST; 32]);
    assert_eq!(code_of(standing(&chain, FIRST)), code::UNAUTHORIZED);
    standing(&chain, SECOND).unwrap();
}

#[test]
fn linked_networks_are_told_the_halos_that_speak_as_their_placements_move() {
    let chain = linked();
    rig::place(&chain, &[FIRST; 32]);
    rig::place(&chain, &[SECOND; 32]);
    name(&chain, &[FIRST, SECOND]);
    assert_eq!(proven(&chain), [relay(FIRST, ""), relay(SECOND, "")]);
    rig::unplace(&chain, &[FIRST; 32]);
    submit(&chain, STRANGER, &Op::Meet).unwrap();
    assert_eq!(proven(&chain), [relay(SECOND, "")]);
    rig::place(&chain, &[FIRST; 32]);
    submit(&chain, STRANGER, &Op::Meet).unwrap();
    assert_eq!(proven(&chain), [relay(FIRST, ""), relay(SECOND, "")]);
}

#[test]
fn halos_named_before_their_placements_counted_stay_named_after_one_stops() {
    let chain = linked();
    rig::place(&chain, &[FIRST; 32]);
    rig::place(&chain, &[SECOND; 32]);
    name(&chain, &[FIRST, SECOND]);
    let crosspond = chain.host(PROGRAM);
    crosspond.borrow_mut().state.remove(&NAMED.key());
    rig::unplace(&chain, &[FIRST; 32]);
    submit(&chain, STRANGER, &Op::Meet).unwrap();
    assert_eq!(proven(&chain), [relay(SECOND, "")]);
    let named = ask(&chain, &Query::Halos, |reply| match reply {
        Reply::Halos(halos) => Some(halos),
        _ => None,
    });
    assert_eq!(named, [relay(FIRST, ""), relay(SECOND, "")]);
}

#[test]
fn a_link_no_halo_speaks_on_says_which_op_ends_that_and_who_sends_it() {
    let chain = linked();
    let nobody = why(&chain).unwrap();
    assert!(nobody.contains("halo's PlaceWithin"), "{nobody}");
    assert!(nobody.contains("the validators' vote names it"), "{nobody}");
    vote(
        &chain,
        &Op::Hold {
            holder: Holder::Account(17),
        },
    )
    .unwrap();
    rig::place(&chain, &[FIRST; 32]);
    let unnamed = why(&chain).unwrap();
    assert!(unnamed.contains(&"0e".repeat(32)), "{unnamed}");
    assert!(unnamed.contains("account 17"), "{unnamed}");
    assert!(unnamed.contains("Halos"), "{unnamed}");
    name(&chain, &[FIRST]);
    assert_eq!(why(&chain), None);
    rig::unplace(&chain, &[FIRST; 32]);
    let stopped = why(&chain).unwrap();
    assert!(stopped.contains(&"0e".repeat(32)), "{stopped}");
    assert!(stopped.contains("halo's PlaceWithin"), "{stopped}");
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    assert_eq!(why(&chain), None);
}

#[test]
fn a_halo_that_runs_crosspond_unnamed_is_listed_so_beside_the_named_ones() {
    let chain = chain();
    for node in [1, 3, 4] {
        rig::place(&chain, &[node; 32]);
    }
    name(&chain, &[2, 3]);
    let all = [
        host(1, false, true),
        host(2, true, false),
        host(3, true, true),
        host(4, false, true),
    ];
    assert_eq!(hosts(&chain, None, 8), (all.to_vec(), None));
    let (page, next) = hosts(&chain, None, 2);
    assert_eq!(page, all[..2]);
    assert_eq!(next, Some(vec![2; 32]));
    let (page, next) = hosts(&chain, next, 2);
    assert_eq!(page, all[2..]);
    assert_eq!(next, None);
}

#[test]
fn a_page_whose_first_computers_sit_idle_still_leads_to_the_ones_that_run() {
    let chain = linked();
    for node in [1, 2, 3, 4] {
        rig::place(&chain, &[node; 32]);
    }
    for node in [1, 2] {
        rig::idle(&chain, &[node; 32]);
    }
    let (page, next) = hosts(&chain, None, 1);
    assert!(page.is_empty());
    let (page, next) = hosts(&chain, next, 1);
    assert!(page.is_empty());
    let (page, next) = hosts(&chain, next, 1);
    assert_eq!(page, [host(3, false, true)]);
    assert_eq!(hosts(&chain, next, 1), (vec![host(4, false, true)], None));
    let unnamed = why(&chain).unwrap();
    assert!(unnamed.contains(&"03".repeat(32)), "{unnamed}");
}

#[test]
fn a_link_names_why_its_letters_are_not_written_only_while_no_halo_writes_them() {
    let chain = linked();
    rig::place(&chain, &[FIRST; 32]);
    rig::place(&chain, &[SECOND; 32]);
    name(&chain, &[FIRST, SECOND]);
    stuck(&chain, FIRST, Way::Writing, Some("no relay was reached"));
    assert_eq!(why(&chain), None);
    stuck(&chain, SECOND, Way::Writing, Some("the lane is cut"));
    let both = why(&chain).unwrap();
    assert!(both.contains("no relay was reached"), "{both}");
    assert!(both.contains("the lane is cut"), "{both}");
    stuck(&chain, SECOND, Way::Writing, None);
    assert_eq!(why(&chain), None);
    stuck(&chain, SECOND, Way::Reading, Some("DeliverProven refused"));
    let unread = why(&chain).unwrap();
    assert!(unread.contains("not taken whole"), "{unread}");
    stuck(&chain, FIRST, Way::Reading, None);
    assert_eq!(why(&chain), None);
}

#[test]
fn letters_no_computer_may_take_abroad_say_whose_word_they_lack() {
    let chain = linked();
    for node in [FIRST, SECOND] {
        rig::place(&chain, &[node; 32]);
        rig::keeps_from(&chain, &[node; 32], &[Capability::Abroad]);
    }
    name(&chain, &[FIRST, SECOND]);
    assert_eq!(why(&chain), None, "the other network reaches this one");
    for node in [FIRST, SECOND] {
        stuck(&chain, node, Way::Writing, Some("no relay was reached"));
    }
    let unlet = why(&chain).unwrap();
    assert!(unlet.contains("connect to no computer outside"), "{unlet}");
    assert!(unlet.contains(&"0e".repeat(32)), "{unlet}");
    assert!(!unlet.contains("no relay was reached"), "{unlet}");
    rig::keeps_from(&chain, &[SECOND; 32], &[]);
    let unreached = why(&chain).unwrap();
    assert!(unreached.contains("no relay was reached"), "{unreached}");
}

#[test]
fn a_halo_that_speaks_no_more_leaves_no_reason_behind() {
    let chain = linked();
    rig::place(&chain, &[FIRST; 32]);
    rig::place(&chain, &[SECOND; 32]);
    name(&chain, &[FIRST, SECOND]);
    stuck(&chain, FIRST, Way::Writing, Some("no relay was reached"));
    stuck(&chain, SECOND, Way::Writing, Some("no relay was reached"));
    assert!(why(&chain).is_some());
    name(&chain, &[SECOND]);
    stuck(&chain, SECOND, Way::Writing, None);
    assert_eq!(why(&chain), None);
}
