//! Every former name there and back: an older view's ask on this host, this view's ask on an older one.
use abi::open::Open;
use node_wire::tells;

use super::*;
use crate::methods::{Tells, encode};

fn asked<Now: Method>(turned: &Turned) -> Now::Request {
    assert_eq!(turned.kind, Now::KIND);
    Now::decode_request(&turned.payload).unwrap()
}

fn asks_now<Former: Method, Now: Method>(ask: Former::Request) -> (Turned, Now::Request) {
    let turned = now(Former::KIND, &Former::encode_request(&ask)).expect("a former name");
    let turned = turned.unwrap_or_else(|error| panic!("{}: {error}", Former::KIND));
    let ask = asked::<Now>(&turned);
    (turned, ask)
}

fn asks_before<Now: Method, Former: Method>(ask: Now::Request) -> (Turned, Former::Request) {
    let turned = before(Now::KIND, &Now::encode_request(&ask)).expect("a name an older host has");
    let ask = asked::<Former>(&turned);
    (turned, ask)
}

fn answers<Asker: Method>(turned: &Turned, body: Vec<u8>) -> Option<Asker::Reply> {
    let answer = turned.answer(&body).unwrap();
    answer.map(|body| Asker::decode_reply(&body).unwrap())
}

const CODE: &str = "sha256:0707070707070707070707070707070707070707070707070707070707070707";

fn put(kind: &str, len: u64) -> PutBlobs {
    let (kind, blob) = (kind.to_owned(), CODE.to_owned());
    let body = BlobBody::Offered { blob, len };
    PutBlobs {
        blobs: vec![NewBlob { kind, body }],
    }
}

#[test]
fn every_former_name_but_the_drawn_one_is_turned_and_no_present_one_is() {
    for kind in ALL {
        let is_turned = now(kind, &[]).is_some();
        assert_eq!(is_turned, *kind != SoundPlay::KIND, "{kind}");
        assert!(!super::super::ALL.contains(kind), "{kind} is asked still");
    }
    for kind in super::super::ALL {
        assert!(now(kind, &[]).is_none(), "{kind}");
    }
}

#[test]
fn a_link_opens_where_its_former_name_said() {
    let link = || "duck://pond/pages/1".to_owned();
    let to = |place| Visit::to(link(), place);
    let (turned, visit) = asks_now::<LinkOpen, LinkVisit>(link());
    assert_eq!(visit, to(LinkPlace::Here));
    assert_eq!(
        answers::<LinkOpen>(&turned, LinkVisit::encode_reply(&())),
        Some(())
    );
    assert_eq!(
        asks_now::<LinkPane, LinkVisit>(link()).1,
        to(LinkPlace::Beside)
    );
    assert_eq!(
        asks_now::<LinkWindow, LinkVisit>(link()).1,
        to(LinkPlace::Window)
    );
    let from = LinkFrom {
        link: link(),
        origin: 7,
    };
    let tagged = Visit {
        origin: Some(7),
        ..to(LinkPlace::Here)
    };
    assert_eq!(asks_now::<LinkOpenFrom, LinkVisit>(from.clone()).1, tagged);

    assert_eq!(
        asks_before::<LinkVisit, LinkOpen>(to(LinkPlace::Here)).1,
        link()
    );
    assert_eq!(
        asks_before::<LinkVisit, LinkPane>(to(LinkPlace::Beside)).1,
        link()
    );
    assert_eq!(
        asks_before::<LinkVisit, LinkWindow>(to(LinkPlace::Window)).1,
        link()
    );
    let (turned, before) = asks_before::<LinkVisit, LinkOpenFrom>(tagged);
    assert_eq!(before, from);
    let answer = LinkOpenFrom::encode_reply(&());
    assert_eq!(answers::<LinkVisit>(&turned, answer), Some(()));
}

#[test]
fn a_put_of_what_the_node_offers_is_one_put_whichever_name_asks_it() {
    let codes = vec![CatalogCode {
        code: CODE.into(),
        len: 3,
        kind: "program".into(),
    }];
    let (turned, ask) = asks_now::<OpCatalogPut, OpPut>(CatalogPut {
        codes: codes.clone(),
    });
    assert_eq!(ask, put("program", 3));
    let unnamed = CatalogCode {
        kind: String::new(),
        ..codes[0].clone()
    };
    let (_, ask) = asks_now::<OpCatalogPut, OpPut>(CatalogPut {
        codes: vec![unnamed],
    });
    assert_eq!(ask, put("program", 3));
    let sent = OpPut::encode_reply(&Putting::Sent(1));
    assert_eq!(answers::<OpCatalogPut>(&turned, sent), None);
    let held = OpPut::encode_reply(&Putting::Held(vec![[7; 32]]));
    assert_eq!(answers::<OpCatalogPut>(&turned, held.clone()), Some(()));
    let (turned, ask) = asks_now::<OpCorePut, OpPut>(CODE.into());
    assert_eq!(ask, put(CORE_KIND, 0));
    assert_eq!(answers::<OpCorePut>(&turned, held), Some(()));

    let done = OpCorePut::encode_reply(&());
    let held = Some(Putting::Held(vec![[7; 32]]));
    let turned = before_offered(&put("program", 3)).expect("an older host's name");
    assert_eq!(asked::<OpCatalogPut>(&turned).codes, codes);
    assert_eq!(answers::<OpPut>(&turned, done.clone()), held);
    let turned = before_offered(&put(CORE_KIND, 0)).expect("an older host's name");
    assert_eq!(asked::<OpCorePut>(&turned), CODE);
    assert_eq!(answers::<OpPut>(&turned, done), held);
    let mut mixed = put("program", 3);
    mixed.blobs.push(NewBlob {
        kind: "chunk".into(),
        body: BlobBody::Bytes(vec![1]),
    });
    assert!(before_offered(&mixed).is_none());
}

#[test]
fn a_former_id_is_drawn_and_named_by_its_prefix() {
    let (turned, length) = asks_now::<HostId, HostRandom>(" call ".into());
    assert_eq!(length, ID_BYTES);
    let drawn = HostRandom::encode_reply(&vec![0xab; ID_BYTES as usize]);
    let id = format!("call-{}", "ab".repeat(ID_BYTES as usize));
    assert_eq!(answers::<HostId>(&turned, drawn), Some(id));
    for prefix in ["", " ", "a b", "a-b", "가"] {
        let turned = now(HostId::KIND, &HostId::encode_request(&prefix.to_owned()));
        assert!(turned.expect("a former name").is_err(), "{prefix:?}");
    }
}

#[test]
fn a_frame_and_the_slot_are_told_in_the_words_each_side_has() {
    let framing = |layout| Framing {
        given: vec![1],
        hears: true,
        layout,
    };
    let framed = |flows| Framed {
        given: vec![1],
        hears: true,
        flows,
    };
    let (told, ()) = asks_now::<FrameGiven, FramingGiven>(());
    let (read, ()) = asks_before::<FramingGiven, FrameGiven>(());
    for (layout, flows) in [(FrameLayout::Fill, false), (FrameLayout::Flow, true)] {
        let item = FramingGiven::encode_reply(&framing(layout));
        assert_eq!(answers::<FrameGiven>(&told, item), Some(framed(flows)));
        let item = FrameGiven::encode_reply(&framed(flows));
        assert_eq!(answers::<FramingGiven>(&read, item), Some(framing(layout)));
    }
    let showing = SlotShowing::default();
    let from = |origin| SlotShowingFrom {
        showing: showing.clone(),
        origin,
    };
    let (told, ()) = asks_now::<WatchSlotShowing, WatchSlotShowingFrom>(());
    let item = WatchSlotShowingFrom::encode_reply(&from(Some(3)));
    assert_eq!(
        answers::<WatchSlotShowing>(&told, item),
        Some(showing.clone())
    );
    let (read, ()) = asks_before::<WatchSlotShowingFrom, WatchSlotShowing>(());
    let item = WatchSlotShowing::encode_reply(&showing);
    assert_eq!(
        answers::<WatchSlotShowingFrom>(&read, item),
        Some(from(None))
    );
}

fn there_and_back<Former: Method, T: tells::Tell>(
    (ask, told): (Former::Request, Former::Reply),
    (asked, answer): (T::Ask, T::Answer),
) where
    Former::Request: Clone + PartialEq + std::fmt::Debug,
    Former::Reply: PartialEq + std::fmt::Debug,
    T::Ask: Clone + PartialEq + std::fmt::Debug,
    T::Answer: PartialEq + std::fmt::Debug,
{
    let (turned, now) = asks_now::<Former, Tells<T>>(ask.clone());
    assert_eq!(now, asked);
    let answered = answers::<Former>(&turned, Tells::<T>::encode_reply(&answer));
    assert_eq!(answered.as_ref(), Some(&told));

    let payload = Tells::<T>::encode_request(&asked);
    let turned = Tells::<T>::former(&payload).expect("a name an older host has");
    assert_eq!(self::asked::<Former>(&turned), ask);
    let answered = answers::<Tells<T>>(&turned, Former::encode_reply(&told));
    assert_eq!(answered, Some(answer));
}

const SHA1: &str = "sha1:0909090909090909090909090909090909090909";

#[test]
fn what_a_node_tells_of_itself_is_the_same_by_either_name() {
    let (key, signed) = (vec![3; 32], Some(8));
    let told = node::NetworkStatus {
        height: 9,
        members: vec![node::Peer {
            key: key.clone(),
            signed,
        }],
    };
    let network = node_wire::Network {
        height: 9,
        members: vec![node_wire::PeerStatus { key, signed }],
    };
    there_and_back::<ChainNetwork, tells::Network>(((), told), ((), network));

    let block = slow_blocks::SlowBlock {
        height: 7,
        total_ms: 300,
        slowest: Some(slow_blocks::SlowestTransaction {
            ms: 100,
            program: "chat".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let told = slow_blocks::SlowBlocksPage {
        tip_height: 9,
        blocks: vec![block],
        next_before: Some(7),
        ..Default::default()
    };
    let slow = tells::SlowBlock {
        height: 7,
        total_ms: 300,
        slowest: Some(tells::SlowestFrame {
            ms: 100,
            program: "chat".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let page = tells::SlowBlocksPage {
        tip_height: 9,
        next_before: Some(7),
        blocks: vec![Open::of(&slow)],
        ..Default::default()
    };
    let (since, before, limit) = (1, Some(9), 1);
    let ask = slow_blocks::SlowBlocksAsk {
        since,
        before,
        limit,
    };
    let asked = tells::SlowBlocksAsk {
        since,
        before,
        limit,
    };
    there_and_back::<ChainSlowBlocks, tells::SlowBlocks>((ask, told), (asked, page));
}

#[test]
fn what_a_node_offers_is_the_same_by_either_name() {
    let asks = || {
        let (after, limit) = (Some("chat".to_owned()), 2);
        let ask = catalog::CatalogAsk {
            after: after.clone(),
            limit,
        };
        (ask, node_wire::CatalogAsk { after, limit })
    };
    let next = || Some("town".to_owned());
    let code = BlobId::Sha256([7; 32]);
    let (id, title, needs) = ("town", "Town", vec!["sessions".to_owned()]);
    let app = catalog::Offered {
        id: id.into(),
        title: title.into(),
        view: true,
        needs: needs.clone(),
        code: CODE.into(),
        code_len: 3,
        params: vec![1],
        ..Default::default()
    };
    let offered = node_wire::Offered {
        id: id.into(),
        title: title.into(),
        summary: String::new(),
        roles: Vec::new(),
        view: true,
        founded: false,
        required: false,
        needs,
        needed_by: Vec::new(),
        code,
        code_len: 3,
        params: vec![1],
    };
    let (ask, asked) = asks();
    let (offered, next_app) = (vec![offered], next());
    let told = catalog::CatalogPage {
        offered: vec![app],
        next: next(),
    };
    let page = node_wire::CatalogPage {
        offered,
        next: next_app,
    };
    there_and_back::<ChainCatalog, tells::Catalog>((ask, told), (asked, page));

    let (ask, asked) = asks();
    let told = catalog::PackPage {
        packed: vec![catalog::Packed {
            name: "web".into(),
            kind: "web".into(),
            blob: CODE.into(),
            len: 3,
        }],
        next: None,
    };
    let page = node_wire::PackPage {
        packed: vec![Open::of(&node_wire::Packed {
            name: "web".into(),
            kind: "web".into(),
            blob: code,
            len: 3,
        })],
        next: None,
    };
    there_and_back::<ChainPacked, tells::Pack>((ask, told), (asked, page));

    let binary = |len| catalog::CoreBinary {
        blob: CODE.into(),
        len,
    };
    let told = catalog::CoreOffer {
        node: vec![4; 32],
        executes: 5,
        commit: Some(SHA1.into()),
        platforms: vec![catalog::CorePlatform {
            name: "linux".into(),
            node: binary(9),
            halo: binary(8),
        }],
    };
    let binary = |len| node_wire::CoreBinary { blob: code, len };
    let offer = node_wire::CoreOffer {
        node: vec![4; 32],
        executes: 5,
        commit: Some(BlobId::Sha1([9; 20])),
        platforms: vec![node_wire::CorePlatform {
            name: "linux".into(),
            node: binary(9),
            halo: binary(8),
        }],
    };
    there_and_back::<ChainCore, tells::Core>(((), told), ((), offer));

    let source = node_wire::CoreSource {
        source: Some(Open::carried(vec![1, 2])),
    };
    let told = Some(vec![1, 2]);
    there_and_back::<ChainCoreSource, tells::CoreSource>(((), told), ((), source));
}

#[test]
fn a_view_that_reads_less_of_a_grown_answer_reads_what_it_knows() {
    let page = node_wire::storage::Page {
        node_key: vec![2],
        observed_at_ms: 1,
        tip_height: 9,
        disk: None,
        workspace: Vec::new(),
        blobs: Default::default(),
        namespaces: node_wire::storage::NamespacePage {
            total: 4,
            rows: Vec::new(),
            next: None,
        },
    };
    let grown = [encode(&page), vec![1, 2, 3]].concat();
    assert_eq!(Tells::<tells::Storage>::decode_reply(&grown), Ok(page));
    let ask = storage::StorageAsk {
        namespace_after: Some("blobs".into()),
        namespace_limit: 2,
    };
    let (turned, asked) = asks_now::<ChainStorage, Tells<tells::Storage>>(ask);
    assert_eq!(asked.namespace_after.as_deref(), Some("blobs"));
    let told = answers::<ChainStorage>(&turned, grown).unwrap();
    assert_eq!((told.tip_height, told.namespaces.total), (9, 4));

    let ask = traffic::Ask {
        peer_after: Some(vec![1]),
        peer_limit: 3,
        ..Default::default()
    };
    let (_, asked) = asks_now::<ChainTraffic, Tells<tells::Traffic>>(ask.clone());
    assert_eq!((asked.peer_after, asked.peer_limit), (Some(vec![1]), 3));
}
