use awaits_role::Resolve as _;
use program::Ticket;
use push_contract::{DAY_MS, LimitReached};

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

/// Whatever fills the `egress` role, and the relay behind it: a request stays open until a test says
/// what comes of it.
struct Relay;

const OPEN: Item<Vec<Ticket>> = Item::new("open");
const BODIES: Item<Vec<Vec<u8>>> = Item::new("bodies");

/// What comes of the open request at this place: the relay's status and body, or a cut connection, and
/// what the relay says of the limit beside it.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Comes {
    of: u32,
    answer: Option<(u16, Vec<u8>)>,
    limit: Option<String>,
}

impl Program for Relay {
    const NAME: &'static str = "relay";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Relay: egress_trait));
    type Op = Comes;
    type Query = ();
    type Reply = Vec<Vec<u8>>;

    fn execute(ctx: &ExecCtx, Comes { of, answer, limit }: Comes) -> Result<(), Error> {
        let mut open = OPEN.get(ctx)?.unwrap_or_default();
        let ticket = open.remove(of as usize);
        OPEN.put(ctx, &open);
        let answer = match answer {
            Some((status, body)) => Ok(abi::encode(&abi::role::halo::http::Response {
                status,
                headers: limit
                    .map(|said| ("Push-Limit-Reached".into(), said))
                    .into_iter()
                    .collect(),
                body,
            })),
            None => Err(program::wrong_state("the connection was cut")),
        };
        ctx.resolve(ticket, answer).map(drop)
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Vec<u8>>, Error> {
        Ok(BODIES.get(ctx)?.unwrap_or_default())
    }
}

impl egress_trait::Egress for Relay {
    fn request(
        ctx: &Ctx,
        request: egress_trait::Request,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(kept_open(ctx, request))
    }
}

fn kept_open(ctx: &Ctx, request: egress_trait::Request) -> Result<(), Error> {
    let parts = request.body.into_iter().map(|id| ctx.blob_get(id).unwrap());
    let mut bodies = BODIES.get(ctx)?.unwrap_or_default();
    bodies.extend(parts.map(|part| part.body));
    BODIES.put(ctx, &bodies);
    let mut open = OPEN.get(ctx)?.unwrap_or_default();
    open.push(ctx.defer()?);
    OPEN.put(ctx, &open);
    Ok(())
}

struct Sending {
    chain: MockChain,
    push: MockHost,
}

impl Sending {
    fn started() -> Self {
        let mut chain = MockChain::founded(MockHost::roles_with(egress_trait::NAME, Relay::NAME));
        chain.seat::<awaits::Awaits>(awaits::PROGRAM);
        chain.seat::<Relay>(Relay::NAME);
        let push = chain.seat_awaiting::<Push>(PROGRAM);
        let route = Routed {
            link: None,
            key: KEY,
            relay: relay(),
        };
        ROUTED.put(&push.exec(MockHost::env(PROGRAM)), &route);
        for (program, number) in [(awaits::PROGRAM, 900), (Relay::NAME, 901), (PROGRAM, 902)] {
            chain.register(program, number);
        }
        for key in [KEY, [13; 32]] {
            chain.hold(key, OWNER);
        }
        Self { chain, push }
    }

    fn body(&self, sequence: u64) -> Vec<u8> {
        batch(sequence)
            .parts(&self.push.query(MockHost::env(PROGRAM)))
            .1
    }

    fn hands_as(&self, key: Key, sequence: u64) -> Result<Vec<u8>, Error> {
        let (header, body) = batch(sequence).parts(&self.push.query(MockHost::env(PROGRAM)));
        let op = Op::SendBatch {
            signed: Signed {
                header,
                signature: vec![1],
            },
            body,
            wakes: Vec::new(),
        };
        self.chain
            .submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
    }

    fn hands_at(&self, height: u64, sequence: u64) {
        self.chain.at(height, 0);
        self.hands_as(KEY, sequence).unwrap();
    }

    fn comes(&self, of: u32, answer: Option<(u16, Vec<u8>)>) {
        self.comes_saying(of, answer, None);
    }

    fn comes_saying(&self, of: u32, answer: Option<(u16, Vec<u8>)>, limit: Option<&str>) {
        let limit = limit.map(str::to_owned);
        let comes = Comes { of, answer, limit };
        self.chain
            .submit(Origin::Root, Relay::NAME, &comes)
            .unwrap();
    }

    fn stands(&self) -> (u64, u64, Stands) {
        let handed: Reply = self.chain.query(PROGRAM, &Query::Handed).unwrap();
        let Reply::Handed(Some(handed)) = handed else {
            panic!("{handed:?}")
        };
        let handed = handed.read().unwrap();
        assert_eq!(handed.key, KEY);
        (handed.sequence, handed.at, handed.stands)
    }

    fn limit_reached(&self, time: u64) -> Option<LimitReached> {
        let now = Env {
            time,
            ..MockHost::env(PROGRAM)
        };
        crate::limit::reached(&self.push.query(now)).unwrap()
    }

    fn holds_a_body(&self) -> bool {
        !self.push.borrow().lines.is_empty()
    }
}

fn receipt() -> Vec<u8> {
    abi::encode(&Receipt { gone: Vec::new() })
}

#[test]
fn a_batch_handed_whole_reaches_the_relay_and_leaves_no_body_behind() {
    let sending = Sending::started();
    assert!(sending.hands_as([13; 32], 1).is_err());
    sending.hands_as(KEY, 1).unwrap();
    let taken: Vec<Vec<u8>> = sending.chain.query(Relay::NAME, &()).unwrap();
    assert_eq!(taken, [sending.body(1)]);
    assert_eq!(sending.stands(), (1, 1, Stands::Out));
    assert!(sending.holds_a_body());
    sending.comes(0, Some((200, receipt())));
    assert_eq!(sending.stands(), (1, 1, Stands::Over));
    assert!(!sending.holds_a_body());
    assert!(sending.push.borrow().blobs.is_empty());
}

#[test]
fn a_batch_is_over_once_the_relay_took_it_or_never_will_and_fails_by_any_other_end() {
    let longer = [receipt(), vec![7]].concat();
    let ends = [
        (200, receipt()),
        (200, longer),
        (400, vec![]),
        (421, vec![]),
    ];
    let failures = [
        Some((200, b"<!doctype html>".to_vec())),
        Some((403, Vec::new())),
        Some((503, Vec::new())),
        None,
    ];
    let answers = ends.map(|answer| (Some(answer), true)).into_iter();
    for (answer, is_over) in answers.chain(failures.map(|answer| (answer, false))) {
        let sending = Sending::started();
        sending.hands_as(KEY, 1).unwrap();
        sending.comes(0, answer.clone());
        let (.., stands) = sending.stands();
        assert_eq!(stands == Stands::Over, is_over, "{answer:?}");
        assert_ne!(stands, Stands::Out, "{answer:?}");
        assert!(!sending.holds_a_body());
    }
}

#[test]
fn of_two_tries_either_ends_the_batch_and_the_newest_alone_fails_it() {
    let sending = Sending::started();
    sending.hands_at(2, 1);
    sending.hands_at(3, 1);
    sending.comes(0, None);
    assert_eq!(sending.stands(), (1, 3, Stands::Out));
    assert!(sending.holds_a_body());
    sending.comes(0, None);
    assert!(matches!(sending.stands(), (1, 3, Stands::Failed { .. })));

    sending.hands_at(4, 1);
    sending.hands_at(5, 1);
    sending.comes(0, Some((200, receipt())));
    assert_eq!(sending.stands(), (1, 5, Stands::Over));
    sending.comes(0, None);
    assert_eq!(sending.stands(), (1, 5, Stands::Over));

    sending.hands_at(6, 2);
    sending.hands_at(7, 2);
    sending.comes(1, Some((200, receipt())));
    sending.hands_at(8, 3);
    sending.comes(0, Some((200, receipt())));
    assert_eq!(sending.stands(), (3, 8, Stands::Out));
    assert!(sending.holds_a_body());
}

#[test]
fn a_batch_on_its_way_as_the_program_changes_fails_and_one_that_is_over_stays_so() {
    let sending = Sending::started();
    let changes = || {
        let from = abi::BlobId::Sha256([6; 32]);
        sending.chain.upgrade(PROGRAM, from).unwrap();
        sending.chain.cancel_parked(PROGRAM);
    };
    changes();
    sending.hands_as(KEY, 1).unwrap();
    changes();
    assert!(matches!(sending.stands(), (1, 1, Stands::Failed { .. })));
    sending.hands_at(2, 1);
    sending.comes(1, Some((200, receipt())));
    changes();
    assert_eq!(sending.stands(), (1, 2, Stands::Over));
}

#[test]
fn a_network_knows_that_its_limit_is_reached_until_the_day_is_over_or_the_relay_says_no_more_of_it()
{
    let sending = Sending::started();
    let reached = LimitReached { day: 5, a_day: 40 };
    let (that_day, the_next) = (6 * DAY_MS - 1, 6 * DAY_MS);
    let answers = |sequence, status, said: Option<&str>| {
        sending.hands_as(KEY, sequence).unwrap();
        sending.comes_saying(0, Some((status, receipt())), said);
        sending.limit_reached(that_day)
    };
    assert_eq!(answers(1, 200, None), None);
    assert_eq!(
        answers(2, 200, Some(&reached.header_value())),
        Some(reached)
    );
    assert_eq!(sending.limit_reached(the_next), None);
    assert_eq!(
        answers(3, 503, None),
        Some(reached),
        "a relay that is down says nothing"
    );
    assert_eq!(answers(3, 200, Some("many")), None);

    sending.hands_as(KEY, 4).unwrap();
    let another = Routed {
        link: None,
        key: [13; 32],
        relay: relay(),
    };
    ROUTED.put(&sending.push.exec(MockHost::env(PROGRAM)), &another);
    sending.comes_saying(0, Some((200, receipt())), Some(&reached.header_value()));
    assert_eq!(
        sending.limit_reached(that_day),
        None,
        "said of the route before"
    );
}
