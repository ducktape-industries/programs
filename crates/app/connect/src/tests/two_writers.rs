//! One person answers one connection request from two devices, in both orders.
use super::*;

fn asked(chain: &MockChain) -> u64 {
    let eddy = account_of(chain, EDDY);
    request(chain, asking(eddy, duet(), 1)).unwrap()
}

#[test]
fn a_connection_approved_from_two_devices_is_made_once() {
    let chain = chain();
    let id = asked(&chain);
    let agent = approve(&chain, EDDY, id).unwrap();
    let kept = rows(&chain);
    assert_eq!(approve(&chain, EDDY, id).unwrap(), agent);
    assert_eq!((rows(&chain), cards(&chain).len()), (kept, 1));
    issue(&chain, issuing(id, 1, 2, 3)).unwrap();
    let late = approve(&chain, EDDY, id).unwrap_err();
    assert_eq!(late.code, code::NOT_FOUND);
    assert!(late.message.contains("connected"), "{}", late.message);
}

#[test]
fn a_decline_after_an_approval_says_it_is_connected() {
    let chain = chain();
    let id = asked(&chain);
    let agent = approve(&chain, EDDY, id).unwrap();
    let late = decline(&chain, EDDY, id).unwrap_err();
    assert_eq!(late.code, code::WRONG_STATE);
    let named = late.message.contains(&format!("agent account {agent}"));
    assert!(named, "{}", late.message);
    issue(&chain, issuing(id, 1, 2, 3)).unwrap();
    assert_eq!(send(&chain, &NODE, 2).unwrap(), b"probed");
}

#[test]
fn an_approval_after_a_decline_connects_nothing_and_says_it_is_over() {
    let chain = chain();
    let id = asked(&chain);
    decline(&chain, EDDY, id).unwrap();
    let late = approve(&chain, EDDY, id).unwrap_err();
    assert_eq!(late.code, code::NOT_FOUND);
    assert!(late.message.contains("is over"), "{}", late.message);
    let eddy = account_of(&chain, EDDY);
    assert!(shown(&chain, eddy).is_empty());
}
