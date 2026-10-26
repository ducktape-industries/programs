//! Ready batches retain event order across gaps, repeats and a restarted stream.
use super::*;

fn batches(chain: &MockChain) -> Vec<Vec<Event>> {
    chain
        .host(ASKER)
        .borrow()
        .state
        .get(&BATCHES.key())
        .map(|bytes| abi::decode(bytes).unwrap())
        .unwrap_or_default()
}

#[test]
fn a_batch_drains_early_events_once_and_preserves_restart_order() {
    let chain = chain();
    serve(&chain, ADA, &[HTTP]).unwrap();
    chain
        .submit(
            Origin::Signed(STRANGER.to_vec()),
            ASKER,
            &Ask::Batch(http_request(HTTP, MESSAGES, Vec::new())),
        )
        .unwrap();
    chain.at(3, 0);
    let event = |seq| Event {
        id: 1,
        seq,
        data: vec![seq as u8],
    };
    submit(&chain, &ADA, &Op::Events(vec![event(2), event(3)])).unwrap();
    assert!(batches(&chain).is_empty());
    submit(&chain, &ADA, &Op::Events(vec![event(0), event(1)])).unwrap();
    assert_eq!(
        batches(&chain),
        [vec![event(0), event(1), event(2), event(3)]]
    );
    submit(&chain, &ADA, &Op::Events(vec![event(2)])).unwrap();
    assert_eq!(batches(&chain).len(), 1);
    submit(
        &chain,
        &ADA,
        &Op::Events(vec![event(4), event(0), event(1)]),
    )
    .unwrap();
    assert_eq!(batches(&chain)[1], [event(4), event(0), event(1)]);
    submit(
        &chain,
        &ADA,
        &Op::EndStream {
            id: 1,
            events: 3,
            end: StreamEnd::Complete {
                status: 200,
                headers: Vec::new(),
            },
        },
    )
    .unwrap();
    assert!(request_row(&chain, 1).is_some());
    submit(&chain, &ADA, &Op::Events(vec![event(2)])).unwrap();
    assert_eq!(batches(&chain)[2], [event(2)]);
    assert!(request_row(&chain, 1).is_none());
}
