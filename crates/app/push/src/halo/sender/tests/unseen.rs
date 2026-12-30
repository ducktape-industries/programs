//! An alert beside another device that is up: it waits, goes to the phone where nobody saw it, never
//! goes where somebody did, and is taken down where it was seen after it went.
use push_contract::Saw;

use super::older::{Carried, Stood};
use super::*;
use crate::seen::Said;

const PHONE: u8 = 1;
const COMPUTER: u8 = 7;

fn received_on(key: u8, through: u64) {
    ON.with_borrow_mut(|node| {
        node.put(RECORD, RECEIVED.key(&ADA), abi::encode(&through));
        node.put(RECORD, RECEIVED_ON.key(&ADA), abi::encode(&vec![key]));
    });
}

fn beside_a_computer() -> MockChain {
    let chain = started();
    phone(PHONE, 1);
    received_on(COMPUTER, 0);
    chain
}

fn alerted(chain: &MockChain, seq: u64) {
    alerts(RECORD, seq, None);
    hears(chain, changed(FOLLOWED, Vec::new())).unwrap();
}

fn waited(chain: &MockChain, through: u64) {
    let row = (WAITED.key(&ADA), Some(abi::encode(&through)));
    hears(chain, changed(OVERDUE, vec![row])).unwrap();
}

fn seen(chain: &MockChain, key: u8, change: u64) {
    let saw = Saw {
        changes: vec![change],
    };
    let said = Said {
        key: vec![key],
        sealed: abi::encode(&Open::of(&saw)),
    };
    let (at, said) = (SEEN.key(&(ADA, change)), abi::encode(&said));
    ON.with_borrow_mut(|node| node.put(crate::PROGRAM, at.clone(), said.clone()));
    hears(chain, changed(SAW, vec![(at, Some(said))])).unwrap();
}

fn closed(is_closed: bool) {
    ON.with_borrow_mut(|node| node.closed = is_closed);
}

fn went() -> Vec<(u8, u64)> {
    sent().into_iter().map(|(key, seq, _)| (key, seq)).collect()
}

fn waits() -> Vec<u64> {
    ON.with_borrow(|node| node.waits.iter().map(|wait| wait.through).collect())
}

fn taken_in() -> Vec<SeenAt> {
    ON.with_borrow(|node| node.taken_in.clone())
}

#[test]
fn an_alert_a_computer_showed_and_nobody_saw_reaches_the_phone_once_it_waited() {
    let chain = beside_a_computer();
    alerted(&chain, 1);
    received_on(COMPUTER, 1);
    assert!(sent().is_empty());
    assert_eq!(waits(), [1]);
    waited(&chain, 1);
    waited(&chain, 1);
    assert_eq!(sent(), [(PHONE, 1, What::Notice)]);
}

#[test]
fn an_alert_seen_or_over_while_it_waits_wakes_no_phone() {
    let chain = beside_a_computer();
    alerted(&chain, 1);
    seen(&chain, COMPUTER, 1);
    let at = SeenAt {
        account: ADA,
        order: 1,
    };
    assert_eq!(taken_in(), [at]);
    received_on(COMPUTER, 1);
    alerted(&chain, 2);
    alerts(RECORD, 3, Some(2));
    waited(&chain, 2);
    assert!(sent().is_empty());
}

#[test]
fn an_alert_seen_after_it_went_is_taken_down_and_not_by_the_phone_it_was_seen_on() {
    let chain = beside_a_computer();
    alerted(&chain, 1);
    alerted(&chain, 2);
    waited(&chain, 2);
    assert_eq!(sent().len(), 2);
    seen(&chain, PHONE, 1);
    assert_eq!(sent().len(), 2);
    seen(&chain, COMPUTER, 2);
    assert_eq!(sent()[2..], [(PHONE, 2, What::Over { added: 2 })]);
    seen(&chain, COMPUTER, 9);
    assert_eq!(sent().len(), 3);
    assert_eq!(taken_in().len(), 3);
}

#[test]
fn no_alert_waits_where_no_other_device_is_up() {
    let chain = started();
    phone(PHONE, 1);
    alerted(&chain, 1);
    received_on(PHONE, 1);
    alerted(&chain, 2);
    received_on(COMPUTER, 1);
    alerted(&chain, 3);
    assert_eq!(went(), [(PHONE, 1), (PHONE, 2), (PHONE, 3)]);
    assert!(waits().is_empty());
}

#[test]
fn alerts_wait_each_its_own_time_and_go_together_once_the_computer_is_gone() {
    let chain = beside_a_computer();
    alerted(&chain, 1);
    alerted(&chain, 2);
    assert_eq!(waits(), [1, 2]);
    received_on(COMPUTER, 2);
    waited(&chain, 1);
    assert_eq!(sent(), [(PHONE, 1, What::Notice)]);
    alerted(&chain, 3);
    waited(&chain, 3);
    assert_eq!(went(), [(PHONE, 1), (PHONE, 2), (PHONE, 3)]);
}

#[test]
fn what_waits_for_a_phone_that_is_gone_goes_to_no_later_one() {
    let chain = beside_a_computer();
    alerted(&chain, 1);
    hears(&chain, changed(ENROLLED, gone(PHONE))).unwrap();
    hears(&chain, changed(ENROLLED, enrolls(phone(2, 2)))).unwrap();
    waited(&chain, 1);
    assert!(sent().is_empty());
}

#[test]
fn every_alert_nobody_saw_goes_from_a_phone_that_is_gone_to_the_one_before_it() {
    let chain = started();
    phone(2, 1);
    phone(PHONE, 2);
    for seq in 1..=4 {
        alerted(&chain, seq);
    }
    seen(&chain, PHONE, 2);
    alerts(RECORD, 5, Some(3));
    hears(&chain, changed(FOLLOWED, Vec::new())).unwrap();
    let before = sent().len();
    hears(&chain, changed(ENROLLED, gone(PHONE))).unwrap();
    assert_eq!(went()[before..], [(2, 1), (2, 4)]);
    hears(&chain, changed(ENROLLED, enrolls(phone(3, 3)))).unwrap();
    assert_eq!(sent().len(), before + 2, "a newer one shows what stands");
}

#[test]
fn an_alert_that_waited_as_the_route_closed_goes_nowhere_once_it_is_back() {
    let chain = beside_a_computer();
    alerted(&chain, 1);
    alerted(&chain, 2);
    closed(true);
    alerts(RECORD, 3, Some(1));
    hears(&chain, changed(FOLLOWED, Vec::new())).unwrap();
    waited(&chain, 2);
    closed(false);
    alerted(&chain, 4);
    assert_eq!(sent(), [(PHONE, 4, What::Notice)]);
    waited(&chain, 4);
    assert_eq!(sent().len(), 1);
}

#[test]
fn what_was_seen_as_the_route_was_closed_is_taken_in_once_it_is_back() {
    let chain = started();
    phone(PHONE, 1);
    alerted(&chain, 1);
    closed(true);
    seen(&chain, COMPUTER, 1);
    assert!(taken_in().is_empty());
    closed(false);
    alerted(&chain, 2);
    let took_down = (PHONE, 1, What::Over { added: 1 });
    assert_eq!(sent()[1..], [(PHONE, 2, What::Notice), took_down]);
    assert_eq!(taken_in().len(), 1);
    alerted(&chain, 3);
    assert_eq!(went()[3..], [(PHONE, 3)]);
}

#[test]
fn an_alert_the_node_refused_to_keep_back_waits_all_the_same() {
    let chain = beside_a_computer();
    alerts(RECORD, 1, None);
    refuses("handed.15");
    assert!(hears(&chain, changed(FOLLOWED, Vec::new())).is_err());
    hears(&chain, unanswered(FOLLOWED, Vec::new())).unwrap();
    assert!(sent().is_empty());
    waited(&chain, 1);
    assert_eq!(sent(), [(PHONE, 1, What::Notice)]);
}

#[test]
fn what_an_older_sender_kept_is_read_once_and_leaves_a_place_it_still_reads() {
    type Older = (ProgramId, u64, u64, u64, Option<Built>, Vec<(u64, Handed)>);
    type Handed = (ProgramId, u64, u64);
    let handed: Handed = (RECORD.to_owned(), 1, 1);
    for kept_in_its_place in [true, false] {
        let marks = match kept_in_its_place {
            true => vec![(ADA, handed.clone())],
            false => Vec::new(),
        };
        let older: Older = (RECORD.to_owned(), 1, 1, 4, None, marks);
        ON.set(Node::default());
        ON.with_borrow_mut(|node| {
            node.secrets.insert(PLACE.into(), abi::encode(&older));
            let marked = abi::encode(&handed);
            node.secrets.insert("marked.15".into(), marked);
        });
        let chain = seated_with(RECORD);
        hears(&chain, Event::Placed { id: 1 }).unwrap();
        phone(PHONE, 1);
        alerts(RECORD, 2, Some(1));
        hears(&chain, changed(FOLLOWED, Vec::new())).unwrap();
        assert_eq!(sent(), [(PHONE, 2, What::Over { added: 1 })]);
        ON.with_borrow(|node| {
            assert!(!node.secrets.contains_key("marked.15"));
            let place: Older = told(&node.secrets[PLACE]);
            assert_eq!((place.1, place.3), (2, 5));
        });
    }
}

/// A place as a sender kept it whose batch's body lay in a bundle of the node's.
fn stood_with_a_batch<M>(mark: M) -> Stood<M> {
    let holder = Holder {
        network: b"net".to_vec(),
        account: ADA,
        key: vec![PHONE],
        generation: 0,
    };
    let told = Told::new(holder, 1, What::Notice);
    let wake = Wake {
        token: vec![PHONE],
        class: Class::Alert,
        letter: Letter::Told(told).written(),
    };
    let body = BlobId::Sha256([6; 32]);
    let held = (body, abi::encode(&vec![wake]));
    ON.with_borrow_mut(|node| node.bodies.push(held));
    let header = Header {
        path: Path::Local {
            network: b"net".to_vec(),
        },
        destination: route().relay.key,
        sequence: 5,
        bytes: 0,
        digest: [0; 32],
    };
    Stood {
        record: RECORD.to_owned(),
        through: 1,
        enrolled: 1,
        batches: 5,
        unanswered: Some(Carried {
            signed: Signed {
                header,
                signature: vec![9; 64],
            },
            body,
            bundle: 3,
            wakes: vec![Retired {
                account: ADA,
                key: vec![PHONE],
                sealed: [0; 32],
            }],
        }),
        marks: vec![(ADA, mark)],
    }
}

fn hands_the_batch_that_stood<M: BorshSerialize>(mark: M) {
    ON.set(Node::default());
    let stood = abi::encode(&stood_with_a_batch(mark));
    ON.with_borrow_mut(|node| node.secrets.insert(PLACE.into(), stood));
    let chain = seated_with(RECORD);
    hears(&chain, Event::Placed { id: 1 }).unwrap();
    phone(PHONE, 1);
    alerts(RECORD, 2, Some(1));
    hears(&chain, changed(FOLLOWED, Vec::new())).unwrap();
    let over = (PHONE, 2, What::Over { added: 1 });
    assert_eq!(sent(), [(PHONE, 1, What::Notice), over]);
    ON.with_borrow(|node| {
        assert_eq!(node.numbers, [5, 6]);
        assert_eq!(node.released, [3]);
    });
}

#[test]
fn a_batch_whose_body_an_older_sender_put_on_the_node_is_handed_once_and_its_bundle_let_go() {
    hands_the_batch_that_stood((RECORD.to_owned(), 1u64, 1u64));
    hands_the_batch_that_stood(Mark {
        through: 1,
        ..Mark::new(RECORD)
    });
}
