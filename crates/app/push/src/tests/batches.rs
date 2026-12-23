use super::*;
use crate::batch::{Batch, Class, Wake};

fn batch(sequence: u64) -> Batch {
    Batch {
        path: inbound(KEY).unwrap().path,
        destination: [13; 32],
        sequence,
        wakes: vec![Wake {
            token: vec![7, 7],
            class: Class::Alert,
            letter: vec![9, 1],
        }],
    }
}

#[test]
fn the_header_binds_the_body_and_its_place_in_the_stream() {
    let host = setup();
    let ctx = host.query(env());
    let (header, body) = batch(4).parts(&ctx);
    assert_eq!(header.bytes, body.len() as u64);
    assert_eq!(header.digest, ctx.sha256(body.as_slice()));
    assert_eq!(abi::decode::<Vec<Wake>>(&body).unwrap(), batch(4).wakes);
    let (later, _) = batch(5).parts(&ctx);
    assert_ne!(
        push_contract::statement("renamed", &header),
        push_contract::statement("renamed", &later)
    );
}

#[test]
fn neither_the_reverse_direction_nor_the_local_path_is_the_inbound_path() {
    let host = setup();
    let ctx = host.exec(env());
    ROUTED.put(
        &ctx,
        &Routed {
            link: Some(LINK),
            key: KEY,
            relay: relay(),
        },
    );
    let outgoing = outbound(&ctx).unwrap().unwrap();
    assert_eq!(outgoing.path.received_on(), Some(3));
    assert_eq!(batch(4).path.received_on(), Some(LINK));
    assert_eq!(local(&ctx, KEY).path.received_on(), None);
    CLOSED.set(true);
    assert_eq!(outbound(&ctx).unwrap(), None);
}

fn asked(at: &str) -> (String, String) {
    let route = Routed {
        link: None,
        key: KEY,
        relay: RelayAt {
            at: at.into(),
            key: [5; 32],
            web: None,
        },
    };
    let host = setup();
    let (header, _) = batch(1).parts(&host.query(env()));
    let signed = Signed {
        header,
        signature: vec![1],
    };
    let egress_contract::Op::Request { request, .. } =
        crate::send::request(&route, &signed, abi::BlobId::Sha256([6; 32]))
    else {
        panic!()
    };
    let egress_contract::Request::Http { service, head, .. } = request else {
        panic!()
    };
    (service, head.target)
}

#[test]
fn a_relay_named_as_a_service_is_asked_at_that_service_and_a_url_through_http() {
    assert_eq!(
        asked("push-relay"),
        ("push-relay".to_owned(), "/v1/batch".to_owned())
    );
    assert_eq!(
        asked("https://push.example.org"),
        (
            egress_contract::HTTP.to_owned(),
            "https://push.example.org/v1/batch".to_owned()
        )
    );
}
