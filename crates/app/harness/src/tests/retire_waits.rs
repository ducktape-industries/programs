//! Waits whose stored rows this code can no longer read go, with their index entries; a row that
//! still reads stays.
use super::schedule::{answered, schemed, turn};
use super::*;
use crate::state::{WAITING, WAITS};

fn seed_a_wait_written_with_a_dropped_event(
    chain: &MockChain,
    id: u64,
    agent: AccountNumber,
    thread: u64,
) {
    let mut row = Vec::new();
    for word in [id, agent, thread, 1] {
        row.extend(word.to_le_bytes());
    }
    row.push(7);
    row.extend(abi::encode(&"j-1".to_owned()));
    let host = chain.host(PROGRAM);
    let mut host = host.borrow_mut();
    host.state.insert(WAITS.key(&id), row);
    host.state.insert(WAITING.key(&(agent, id)), Vec::new());
}

fn retire(chain: &MockChain, ids: Vec<u64>) -> Vec<u64> {
    abi::decode(
        &chain
            .submit(signed(ADA), PROGRAM, &Op::RetireWaits { ids })
            .unwrap(),
    )
    .unwrap()
}

#[test]
fn a_wait_row_that_no_longer_reads_goes_with_its_index_and_its_agents_waits_read_again() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wait for it", Some(WINDOW));
    turn(
        &world,
        3,
        &[("wait", "wait_for", json!({ "event": { "height": 50 } }))],
    );
    let kept = answered(chain, thread, "wait")["wait"].as_u64().unwrap();
    seed_a_wait_written_with_a_dropped_event(chain, 900, world.agent, thread);
    let waits = Query::Waits {
        agent: world.agent,
        page: PageRequest {
            after: None,
            limit: None,
        },
    };
    let refused: Result<Reply, _> = chain.query(PROGRAM, &waits);
    let Err(refused) = refused else {
        panic!("a row that no longer reads refuses its agent's waits")
    };
    assert_eq!(refused.code, code::CORRUPT);
    assert_eq!(retire(chain, vec![900, kept, 901]), vec![900]);
    let host = chain.host(PROGRAM);
    let held = |key: Vec<u8>| host.borrow().state.contains_key(&key);
    assert!(!held(WAITS.key(&900u64)));
    assert!(!held(WAITING.key(&(world.agent, 900u64))));
    assert!(held(WAITS.key(&kept)));
    let Reply::Waits(page) = chain.query(PROGRAM, &waits).unwrap() else {
        panic!("the agent's waits read again")
    };
    let ids: Vec<u64> = page.items.iter().map(|row| row.id).collect();
    assert_eq!(ids, [kept]);
    let Reply::Wait(Some(row)) = chain.query(PROGRAM, &Query::Wait { wait: kept }).unwrap() else {
        panic!("the wait that reads stays")
    };
    assert_eq!(row.ended, None);
}

#[test]
fn an_upgrade_removes_a_wait_that_no_longer_reads_and_keeps_the_others() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wait for it", Some(WINDOW));
    turn(
        &world,
        3,
        &[("wait", "wait_for", json!({ "event": { "height": 50 } }))],
    );
    let kept = answered(chain, thread, "wait")["wait"].as_u64().unwrap();
    seed_a_wait_written_with_a_dropped_event(chain, 900, world.agent, thread);
    let mut after = None;
    loop {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        after = crate::waits::retire_unreadable_page(&ctx, after, 1).unwrap();
        if after.is_none() {
            break;
        }
    }
    let host = chain.host(PROGRAM);
    let held = |key: Vec<u8>| host.borrow().state.contains_key(&key);
    assert!(!held(WAITS.key(&900u64)));
    assert!(!held(WAITING.key(&(world.agent, 900u64))));
    assert!(held(WAITS.key(&kept)));
}
