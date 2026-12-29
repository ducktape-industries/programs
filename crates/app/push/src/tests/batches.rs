use std::cell::RefCell;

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
    let sent = crate::send::request(&route, &signed, abi::BlobId::Sha256([6; 32]));
    (sent.service, sent.head.target)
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
            egress_trait::WEB.to_owned(),
            "https://push.example.org/v1/batch".to_owned()
        )
    );
}

thread_local! {
    static TAKEN: RefCell<Vec<Vec<u8>>> = RefCell::default();
}

/// Whatever fills the `egress` role, and the relay behind it.
struct Relay;

impl Program for Relay {
    const NAME: &'static str = "relay";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Relay: egress_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Relay {
    async fn execute(_: Ctx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl egress_trait::Egress for Relay {
    fn request(
        ctx: &Ctx,
        request: egress_trait::Request,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(taken(ctx, request))
    }
}

fn taken(ctx: &Ctx, request: egress_trait::Request) -> Result<(), Error> {
    let parts = request.body.into_iter().map(|id| ctx.blob_get(id).unwrap());
    TAKEN.with_borrow_mut(|taken| taken.extend(parts.map(|part| part.body)));
    ctx.set_return_data(abi::encode(&abi::role::halo::http::Response {
        status: 200,
        headers: Vec::new(),
        body: abi::encode(&Receipt { gone: Vec::new() }),
    }));
    Ok(())
}

#[test]
fn a_batch_handed_whole_reaches_the_relay_and_leaves_no_body_behind() {
    TAKEN.take();
    let mut chain = MockChain::founded(MockHost::roles_with(egress_trait::NAME, Relay::NAME));
    chain.seat_awaiting::<Relay>(Relay::NAME);
    let push = chain.seat_awaiting::<Push>(PROGRAM);
    let route = Routed {
        link: None,
        key: KEY,
        relay: relay(),
    };
    ROUTED.put(&push.exec(MockHost::env(PROGRAM)), &route);
    for key in [KEY, [13; 32]] {
        chain.hold(key, OWNER);
    }
    let (header, body) = batch(1).parts(&push.query(MockHost::env(PROGRAM)));
    let op = Op::SendBatch {
        signed: Signed {
            header,
            signature: vec![1],
        },
        body: body.clone(),
        wakes: Vec::new(),
    };
    let stranger = Origin::Signed(vec![13; 32]);
    assert!(chain.submit(stranger, PROGRAM, &op).is_err());
    let sender = Origin::Signed(KEY.to_vec());
    chain.submit(sender, PROGRAM, &op).unwrap();
    assert_eq!(TAKEN.take(), [body]);
    assert!(push.borrow().lines.is_empty());
    assert!(push.borrow().blobs.is_empty());
}
