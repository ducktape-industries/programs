//! A read whose connection gave way to another is asked again, and no view hears of it.
use futures::executor::block_on;
use futures::{FutureExt, StreamExt};

use super::{Answer, Error, Host};
use crate::methods::{
    BlobGet, Call, ChainHeads, ClockTicks, Head, Method, NamedSubmit, StoreGet, refusal,
};
use crate::wire::Request;

fn gave_way() -> Answer {
    Err(Error::new(
        refusal::STALE_CONNECTION,
        "view belongs to a previous network connection",
    ))
}

fn sent<const MANY: usize>(host: &Host) -> [Request; MANY] {
    let sent = host.drain_outbox();
    sent.try_into().expect("as many requests")
}

#[test]
fn a_read_whose_connection_gave_way_is_asked_again_and_hears_the_answer_alone() {
    let host = Host::default();
    let kept = host.ask::<StoreGet>("names".to_owned());
    let [first] = sent(&host);
    host.fulfill(first.id, gave_way(), true);
    let [again] = sent(&host);
    assert_eq!(again, first);
    host.fulfill(again.id, Ok(StoreGet::encode_reply(&Some(vec![7]))), true);
    assert_eq!(block_on(kept), Ok(Some(vec![7])));
}

#[test]
fn a_read_refused_again_waits_for_the_app_or_the_person_and_for_no_clock() {
    let host = Host::default();
    let _heads = host.subscribe::<ChainHeads>(());
    let _ticks = host.subscribe::<ClockTicks>(1_000);
    let mut read = host.ask::<BlobGet>("sha256:07".to_owned()).boxed_local();
    let [heads, ticks, asked] = sent(&host);
    host.fulfill(asked.id, gave_way(), true);
    let [again] = sent(&host);
    host.fulfill(again.id, gave_way(), true);
    let [] = sent(&host);
    assert!((&mut read).now_or_never().is_none(), "it is told nothing");
    assert!(!host.waits_for_an_answer(), "none is on its way");
    host.fulfill(ticks.id, Ok(ClockTicks::encode_reply(&())), false);
    let [] = sent(&host);
    let head = Head {
        height: 8,
        time: 0,
        id: [8; 32],
    };
    host.fulfill(heads.id, Ok(ChainHeads::encode_reply(&head)), false);
    let [told] = sent(&host);
    assert_eq!(told, asked);
    host.fulfill(told.id, gave_way(), true);
    let [] = sent(&host);
    host.asks_what_waits();
    let [pressed] = sent(&host);
    assert_eq!(pressed, asked);
    host.fulfill(pressed.id, Ok(BlobGet::encode_reply(&Some(vec![7]))), true);
    assert_eq!(block_on(read), Ok(Some(vec![7])));
}

#[test]
fn a_write_is_told_that_its_connection_gave_way() {
    let host = Host::default();
    let written = host.ask::<NamedSubmit>(Call {
        target: "shop".to_owned(),
        body: vec![1],
    });
    let [write] = sent(&host);
    host.fulfill(write.id, gave_way(), true);
    let [] = sent(&host);
    let refused = block_on(written).unwrap_err();
    assert_eq!(refused.code, refusal::STALE_CONNECTION);
}

#[test]
fn a_feed_that_told_something_ends_as_its_connection_gives_way() {
    let host = Host::default();
    let mut heads = host.subscribe::<ChainHeads>(());
    let [feed] = sent(&host);
    let head = Head {
        height: 8,
        time: 0,
        id: [8; 32],
    };
    host.fulfill(feed.id, Ok(ChainHeads::encode_reply(&head)), false);
    host.fulfill(feed.id, gave_way(), true);
    let [] = sent(&host);
    assert_eq!(block_on(heads.next()), Some(Ok(head)));
    let ended = block_on(heads.next()).unwrap().unwrap_err();
    assert_eq!(
        ended.code,
        refusal::STALE_CONNECTION,
        "it may have missed some"
    );
}

#[test]
fn a_read_let_go_while_it_waits_is_neither_asked_nor_cancelled() {
    let host = Host::default();
    let read = host.ask::<StoreGet>("names".to_owned());
    let [asked] = sent(&host);
    host.fulfill(asked.id, gave_way(), true);
    let [again] = sent(&host);
    host.fulfill(again.id, gave_way(), true);
    drop(read);
    host.asks_what_waits();
    let [] = sent(&host);
    assert!(host.drain_cancels().is_empty(), "the app is done with it");
}
