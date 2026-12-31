//! A host built before a name was merged into another is asked again by the name it knows.
use futures::{FutureExt, StreamExt};
use node_wire::CORE_KIND;
use node_wire::tells::{self, Tell};

use super::{Answer, Error, Host};
use crate::methods::former::node::{NetworkStatus, Peer};
use crate::methods::former::{
    CatalogPut, ChainCore, ChainNetwork, FrameGiven, Framed, LinkFrom, LinkOpen, LinkOpenFrom,
    LinkPane, LinkWindow, OpCatalogPut, OpCorePut, WatchSlotShowing,
};
use crate::methods::{
    BlobBody, FrameLayout, FramingGiven, HostMethods, Hosted, LinkPlace, LinkVisit, Method,
    NewBlob, OpPut, PUTS_OFFERED, PutBlobs, SlotShowing, Tells, Visit, WatchSlotShowingFrom,
    refusal,
};
use crate::wire::Request;

const CODE: &str = "sha256:0707070707070707070707070707070707070707070707070707070707070707";

fn sent(host: &Host) -> Request {
    let [request] = host.drain_outbox().try_into().expect("one request");
    request
}

fn unknown() -> Answer {
    Err(Error::new(refusal::UNKNOWN_REQUEST, "no such method"))
}

fn asked_again<Now: Method, Before: Method>(host: &Host) -> (u64, Before::Request) {
    let first = sent(host);
    assert_eq!(first.kind, Now::KIND);
    host.fulfill(first.id, unknown(), true);
    let again = sent(host);
    assert_eq!((again.id, again.kind.as_str()), (first.id, Before::KIND));
    (again.id, Before::decode_request(&again.payload).unwrap())
}

#[test]
fn an_older_host_opens_a_link_by_the_name_it_knows() {
    let host = Host::default();
    host.open_link("a");
    assert_eq!(asked_again::<LinkVisit, LinkOpen>(&host).1, "a");
    host.visit(Visit::to("b", LinkPlace::Beside));
    assert_eq!(asked_again::<LinkVisit, LinkPane>(&host).1, "b");
    host.visit(Visit::to("c", LinkPlace::Window));
    assert_eq!(asked_again::<LinkVisit, LinkWindow>(&host).1, "c");
    let origin = Some(7);
    host.visit(Visit {
        origin,
        ..Visit::to("d", LinkPlace::Here)
    });
    let (link, origin) = ("d".to_owned(), 7);
    let (id, from) = asked_again::<LinkVisit, LinkOpenFrom>(&host);
    assert_eq!(from, LinkFrom { link, origin });
    host.fulfill(id, Ok(LinkOpenFrom::encode_reply(&())), true);
    assert!(host.drain_outbox().is_empty());
    assert!(host.lacked().is_empty() && !host.wants_hosted());
}

#[test]
fn a_card_opens_here_until_the_host_is_known_to_draw_one() {
    let host = Host::default();
    let opens = |place| {
        host.visit(Visit::to("duck://chat/room", LinkPlace::Card));
        let sent = sent(&host);
        assert_eq!(sent.kind, LinkVisit::KIND);
        assert_eq!(
            LinkVisit::decode_request(&sent.payload).unwrap(),
            Visit::to("duck://chat/room", place)
        );
    };
    opens(LinkPlace::Here);
    assert!(host.wants_hosted());
    host.learn(Hosted {
        level: crate::wire::CARD_LEVEL - 1,
        ..Hosted::default()
    });
    opens(LinkPlace::Here);
    let host = Host::default();
    let asking = host.hosted();
    let request = sent(&host);
    let hosted = Hosted {
        level: crate::wire::CARD_LEVEL,
        ..Hosted::default()
    };
    host.fulfill(request.id, Ok(HostMethods::encode_reply(&hosted)), true);
    assert_eq!(asking.now_or_never(), Some(Some(hosted)));
    let card = Visit::to("duck://chat/room", LinkPlace::Card);
    host.visit(card.clone());
    assert_eq!(
        LinkVisit::decode_request(&sent(&host).payload).unwrap(),
        card
    );
}

#[test]
fn a_host_that_knows_the_name_is_asked_once() {
    let host = Host::default();
    host.open_link("a");
    let request = sent(&host);
    host.fulfill(request.id, Ok(LinkVisit::encode_reply(&())), true);
    host.fulfill(request.id, unknown(), true);
    assert!(host.drain_outbox().is_empty());
}

#[test]
fn an_email_address_is_opened_and_a_host_from_before_it_is_said_to_be_older() {
    let host = Host::default();
    host.open_link("https://example.org");
    assert!(!host.wants_hosted());
    host.open_link("mailto:mina@example.org");
    assert!(host.wants_hosted());
    let hosted = |level| Hosted {
        level,
        ..Hosted::default()
    };
    host.learn(hosted(crate::wire::MAIL_LEVEL - 1));
    assert_eq!(host.lacked(), [LinkVisit::KIND]);
    host.learn(hosted(crate::wire::MAIL_LEVEL));
    assert!(host.lacked().is_empty());
}

#[test]
fn a_host_that_refuses_both_names_is_older_only_where_it_came_before_the_former_one() {
    let host = Host::default();
    let ask = host.ask::<Tells<tells::Core>>(());
    let (id, ()) = asked_again::<Tells<tells::Core>, ChainCore>(&host);
    host.fulfill(id, unknown(), true);
    let refused = ask.now_or_never().expect("an answer").unwrap_err();
    assert_eq!(refused.code, refusal::UNKNOWN_REQUEST);
    assert!(host.wants_hosted());
    let hosted = |level| Hosted {
        level,
        ..Hosted::default()
    };
    host.learn(hosted(ChainCore::SINCE - 1));
    assert_eq!(host.lacked(), [ChainCore::KIND]);
    host.learn(hosted(ChainCore::SINCE));
    assert!(host.lacked().is_empty(), "its node has none to tell");
}

#[test]
fn a_subscription_to_an_older_host_reads_every_item_in_the_present_words() {
    let host = Host::default();
    let mut framing = host.subscribe::<FramingGiven>(());
    let (id, ()) = asked_again::<FramingGiven, FrameGiven>(&host);
    for flows in [true, false] {
        let framed = Framed {
            given: vec![1],
            hears: true,
            flows,
        };
        host.fulfill(id, Ok(FrameGiven::encode_reply(&framed)), false);
        let given = framing.next().now_or_never().flatten().expect("an item");
        let given = given.unwrap();
        assert_eq!((given.given, given.hears), (vec![1], true));
        assert_eq!(given.layout == FrameLayout::Flow, flows);
    }
    let mut showing = host.subscribe::<WatchSlotShowingFrom>(());
    let (id, ()) = asked_again::<WatchSlotShowingFrom, WatchSlotShowing>(&host);
    let item = Ok(WatchSlotShowing::encode_reply(&SlotShowing::default()));
    host.fulfill(id, item, false);
    let from = showing.next().now_or_never().flatten().expect("an item");
    assert_eq!(from.unwrap().origin, None);
}

#[test]
fn an_older_host_tells_what_it_had_a_name_for() {
    let host = Host::default();
    let network = host.ask::<Tells<tells::Network>>(());
    let (id, ()) = asked_again::<Tells<tells::Network>, ChainNetwork>(&host);
    let (key, signed) = (vec![3; 32], Some(8));
    let told = NetworkStatus {
        height: 9,
        members: vec![Peer { key, signed }],
    };
    host.fulfill(id, Ok(ChainNetwork::encode_reply(&told)), true);
    let network = network.now_or_never().expect("an answer").unwrap();
    assert_eq!((network.height, network.members[0].signed), (9, Some(8)));
}

enum Weather {}

impl Tell for Weather {
    const NAME: &'static str = "weather";
    const ROUTE: &'static str = "/v1/tells/weather";
    type Ask = u8;
    type Answer = String;
}

#[test]
fn what_an_older_host_had_no_name_for_is_asked_once() {
    let host = Host::default();
    let ask = host.ask::<Tells<Weather>>(7);
    let request = sent(&host);
    assert_eq!(Tells::<Weather>::decode_request(&request.payload), Ok(7));
    host.fulfill(request.id, unknown(), true);
    let refused = ask.now_or_never().expect("an answer").unwrap_err();
    assert_eq!(refused.code, refusal::UNKNOWN_REQUEST);
    assert!(host.drain_outbox().is_empty());
}

#[test]
fn a_request_dropped_before_its_answer_is_not_asked_again() {
    let host = Host::default();
    let framing = host.subscribe::<FramingGiven>(());
    let request = sent(&host);
    drop(framing);
    assert_eq!(host.drain_cancels(), [request.id]);
    host.fulfill(request.id, unknown(), true);
    assert!(host.drain_outbox().is_empty());
}

fn offered(kind: &str) -> PutBlobs {
    let (kind, blob) = (kind.to_owned(), CODE.to_owned());
    let body = BlobBody::Offered { blob, len: 3 };
    PutBlobs {
        blobs: vec![NewBlob { kind, body }],
    }
}

fn asked_what_it_lists(host: &Host, kinds: Vec<String>) {
    let request = sent(host);
    assert_eq!(request.kind, HostMethods::KIND);
    let hosted = Hosted {
        level: crate::wire::WIRE_LEVEL,
        kinds,
    };
    host.fulfill(request.id, Ok(HostMethods::encode_reply(&hosted)), true);
}

#[test]
fn what_the_node_offers_is_put_by_the_name_the_host_lists() {
    let host = Host::default();
    let mut put = host.put(offered("program")).boxed_local();
    asked_what_it_lists(&host, vec![PUTS_OFFERED.to_owned()]);
    assert!(put.as_mut().now_or_never().is_none());
    let request = sent(&host);
    assert_eq!(request.kind, OpPut::KIND);
    assert_eq!(
        OpPut::decode_request(&request.payload),
        Ok(offered("program"))
    );

    let mut put = host.put(offered("program")).boxed_local();
    asked_what_it_lists(&host, Vec::new());
    assert!(put.as_mut().now_or_never().is_none());
    let request = sent(&host);
    assert_eq!(request.kind, OpCatalogPut::KIND);
    let CatalogPut { codes } = OpCatalogPut::decode_request(&request.payload).unwrap();
    assert_eq!((codes[0].code.as_str(), codes[0].len), (CODE, 3));
    host.fulfill(request.id, Ok(OpCatalogPut::encode_reply(&())), true);
    assert_eq!(put.now_or_never(), Some(Ok(vec![[7; 32]])));

    let mut put = host.put(offered(CORE_KIND)).boxed_local();
    asked_what_it_lists(&host, Vec::new());
    assert!(put.as_mut().now_or_never().is_none());
    let request = sent(&host);
    assert_eq!(request.kind, OpCorePut::KIND);
    assert_eq!(OpCorePut::decode_request(&request.payload).unwrap(), CODE);
}
