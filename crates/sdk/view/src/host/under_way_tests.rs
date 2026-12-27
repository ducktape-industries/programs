//! A view says that something is being done only once the person was asked all there was to ask.
use futures::FutureExt;

use super::Host;
use crate::methods::{Call, HostMethods, HostRandom, Hosted, Method, NamedSubmit, OpBulk, OpOut};
use crate::wire::{Request, WIRE_LEVEL};

fn sent(host: &Host) -> Request {
    let [request] = host.drain_outbox().try_into().expect("one request");
    request
}

fn buys() -> Call {
    Call {
        target: "shop".to_owned(),
        body: vec![1],
    }
}

fn says_what_it_answers(host: &Host, kinds: &[&str]) {
    let asked = sent(host);
    assert_eq!(asked.kind, HostMethods::KIND);
    let hosted = Hosted {
        level: WIRE_LEVEL,
        kinds: kinds.iter().map(|&kind| kind.to_owned()).collect(),
    };
    host.fulfill(asked.id, Ok(HostMethods::encode_reply(&hosted)), true);
}

#[test]
fn an_op_is_under_way_once_the_app_asks_the_person_nothing_more_about_it() {
    for (told, bulk) in [(true, false), (false, false), (true, true)] {
        let host = Host::default();
        let (telling, is_out) = host.under_way();
        let mut is_out = is_out.boxed_local();
        let _drawn = telling.ask::<HostRandom>(4);
        let _ = sent(&host);
        assert_eq!((&mut is_out).now_or_never(), None, "no op is asked yet");
        let _op = match bulk {
            true => telling.ask::<OpBulk>(Vec::new()).map(|_| ()).boxed_local(),
            false => telling.ask::<NamedSubmit>(buys()).map(|_| ()).boxed_local(),
        };
        let op = sent(&host);
        assert_eq!((&mut is_out).now_or_never(), None);
        says_what_it_answers(&host, &[OpOut::KIND]);
        assert_eq!((&mut is_out).now_or_never(), None);
        let asked = sent(&host);
        assert_eq!(asked.kind, OpOut::KIND);
        assert_eq!(OpOut::decode_request(&asked.payload), Ok(op.id));
        assert_eq!((&mut is_out).now_or_never(), None, "the person decides");
        host.fulfill(asked.id, Ok(OpOut::encode_reply(&told)), true);
        assert_eq!(is_out.now_or_never(), Some(told));
    }
}

#[test]
fn an_app_that_cannot_tell_is_asked_nothing_it_does_not_know() {
    let host = Host::default();
    let (telling, is_out) = host.under_way();
    let mut is_out = is_out.boxed_local();
    let _op = telling.ask::<NamedSubmit>(buys());
    let _ = sent(&host);
    assert_eq!((&mut is_out).now_or_never(), None);
    says_what_it_answers(&host, &[NamedSubmit::KIND]);
    assert_eq!(is_out.now_or_never(), Some(true));
    assert!(host.drain_outbox().is_empty() && host.lacked().is_empty());
}

#[test]
fn an_act_that_asks_no_op_after_all_was_never_under_way() {
    let host = Host::default();
    let (telling, is_out) = host.under_way();
    drop(telling);
    assert_eq!(is_out.now_or_never(), Some(false));
}
