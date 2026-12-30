//! A batch the relay was not done with as the run that handed it ended: it is handed again under its own
//! number until the relay is, wakes nobody twice, and what is due meanwhile goes behind it as it stands
//! by then.
use super::*;

fn follows(chain: &MockChain) {
    hears(chain, changed(FOLLOWED, Vec::new())).unwrap();
}

fn with_a_phone() -> MockChain {
    let chain = started();
    hears(&chain, changed(ENROLLED, enrolls(phone(1, 1)))).unwrap();
    made();
    chain
}

fn batches() -> Vec<String> {
    let mut made = made();
    made.retain(|made| made.starts_with("batch "));
    made
}

fn numbers() -> Vec<u64> {
    ON.with_borrow(|node| node.numbers.clone())
}

fn went() -> Vec<(u8, u64)> {
    sent().into_iter().map(|(key, seq, _)| (key, seq)).collect()
}

#[test]
fn a_batch_that_never_landed_is_handed_whole_before_a_later_one() {
    let chain = with_a_phone();
    alerts(RECORD, 1, None);
    refuses(LAND);
    assert!(hears(&chain, changed(FOLLOWED, Vec::new())).is_err());
    assert!(sent().is_empty());
    alerts(RECORD, 2, None);
    follows(&chain);
    assert_eq!(went(), [(1, 1), (1, 2)]);
    assert_eq!(numbers(), [1, 2]);
}

#[test]
fn a_batch_that_fails_once_it_landed_goes_again_by_itself_and_wakes_nobody_twice() {
    for fails in [Relay::IsDown, Relay::TakesUnheard] {
        let chain = with_a_phone();
        relay([fails; 3]);
        alerts(RECORD, 1, None);
        follows(&chain);
        assert_eq!(went(), [(1, 1)], "{fails:?}");
        assert_eq!(batches(), ["batch 1"; 4], "{fails:?}");
        follows(&chain);
        assert!(batches().is_empty(), "{fails:?}");
    }
}

#[test]
fn a_sender_that_starts_again_hands_the_batch_that_failed_meanwhile() {
    let chain = with_a_phone();
    relay([Relay::IsDown]);
    alerts(RECORD, 1, None);
    runs(&chain, &changed(FOLLOWED, Vec::new())).unwrap();
    let (key, row) = ON.with_borrow_mut(Node::comes_back).unwrap();
    assert!(sent().is_empty());
    let chain = seated_with(RECORD);
    hears(&chain, Event::Placed { id: 2 }).unwrap();
    hears(&chain, seeded(ANSWERED, vec![(key, row.unwrap())])).unwrap();
    assert_eq!(went(), [(1, 1)]);
}

#[test]
fn a_batch_no_computer_answered_goes_again_as_the_next_notice_comes_and_before_it() {
    let chain = with_a_phone();
    relay([Relay::IsSilent]);
    alerts(RECORD, 1, None);
    follows(&chain);
    follows(&chain);
    assert!(sent().is_empty());
    assert_eq!(batches(), ["batch 1"]);
    alerts(RECORD, 2, None);
    follows(&chain);
    assert_eq!(went(), [(1, 1), (1, 2)]);
    assert_eq!(batches(), ["batch 1", "batch 2"]);
    assert_eq!(numbers(), [1, 2]);
}

#[test]
fn a_batch_that_is_out_is_handed_again_once_for_each_notice_to_a_phone_and_for_nothing_else() {
    let chain = with_a_phone();
    relay([Relay::IsSilent; 4]);
    alerts(RECORD, 1, None);
    follows(&chain);
    assert_eq!(batches(), ["batch 1"]);
    alerts(RECORD, 2, None);
    follows(&chain);
    assert_eq!(batches(), ["batch 1"]);
    for seq in 3..6 {
        tells(RECORD, seq, None, Strength::Quiet);
        follows(&chain);
    }
    let waited = (WAITED.key(&ADA), Some(abi::encode(&2u64)));
    hears(&chain, changed(OVERDUE, vec![waited])).unwrap();
    let moved = (MOVED.key(&"task/7".to_owned()), Some(abi::encode(&1u64)));
    hears(&chain, changed(CARDED, vec![moved])).unwrap();
    assert!(batches().is_empty());
    alerts(RECORD, 6, None);
    follows(&chain);
    assert_eq!(batches(), ["batch 1"]);
    hears(&chain, changed(ENROLLED, gone(1))).unwrap();
    alerts(RECORD, 7, None);
    follows(&chain);
    assert!(batches().is_empty());
}

#[test]
fn an_alert_taken_back_before_the_relay_is_back_is_never_shown() {
    let chain = with_a_phone();
    relay([Relay::IsSilent, Relay::IsSilent]);
    alerts(RECORD, 1, None);
    follows(&chain);
    alerts(RECORD, 2, None);
    follows(&chain);
    let further_than_one_page = u64::from(MAX_PAGE) + 5;
    for seq in 3..further_than_one_page {
        tells(RECORD, seq, None, Strength::Quiet);
    }
    alerts(RECORD, further_than_one_page, Some(2));
    alerts(RECORD, further_than_one_page + 1, None);
    follows(&chain);
    let its_end = (1, further_than_one_page, What::Over { added: 2 });
    let the_next = (1, further_than_one_page + 1, What::Notice);
    assert_eq!(sent(), [(1, 1, What::Notice), its_end, the_next]);
}

#[test]
fn what_went_to_a_phone_that_is_gone_goes_to_the_one_before_it_once_the_relay_is_back() {
    let chain = started();
    phone(2, 1);
    hears(&chain, changed(ENROLLED, enrolls(phone(1, 2)))).unwrap();
    relay([Relay::IsSilent]);
    alerts(RECORD, 1, None);
    follows(&chain);
    hears(&chain, changed(ENROLLED, gone(1))).unwrap();
    assert!(sent().is_empty());
    let chain = seated_with(RECORD);
    alerts(RECORD, 2, None);
    follows(&chain);
    assert_eq!(went(), [(1, 1), (2, 1), (2, 2)]);
}

#[test]
fn a_batch_of_a_route_that_is_gone_is_handed_to_nobody() {
    let chain = with_a_phone();
    relay([Relay::IsSilent, Relay::Takes, Relay::IsSilent]);
    alerts(RECORD, 1, None);
    follows(&chain);
    ON.with_borrow_mut(|node| node.has_moved = true);
    alerts(RECORD, 2, None);
    follows(&chain);
    assert_eq!(went(), [(1, 2)]);

    alerts(RECORD, 3, None);
    follows(&chain);
    ON.with_borrow_mut(|node| node.closed = true);
    follows(&chain);
    ON.with_borrow_mut(|node| node.closed = false);
    alerts(RECORD, 4, None);
    follows(&chain);
    assert_eq!(went(), [(1, 2), (1, 4)]);
}
