//! Egress's placed code without a halo: where a request goes, how its answer or its events come back,
//! how much of a server that sends without end is read, and that a request the chain ended is answered by
//! nobody.
use std::cell::Cell;
use std::rc::Rc;

use abi::BLOCK_BYTES;
use abi::role::halo::http::{Head, Method, Opened, Response};
use abi::role::halo::{HTTP_NEXT, HTTP_WHILE, Row, Rows, SUBMIT};
use egress_contract::{Answer, Delivery, HTTP, Op, Request, RequestRow, StreamEnd};
use program::awaiting::{Step, resume, start};
use program::{Awaiting, Ctx, Error, MockHost, Program, QueryCtx, code};
use store::Map;

use crate::sent::{BROKEN, EVENT_TOO_LONG, answered, end_to_end, event_stream, joined, numbered};

const CALLS: Map<u64, (halo_queue::Call, u64)> = Map::new("queue/call/");

struct Sends;

impl Program for Sends {
    const NAME: &'static str = egress::PROGRAM;
    type Op = RequestRow;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Sends {
    async fn execute(ctx: Ctx, row: RequestRow) -> Result<(), Error> {
        answered(&ctx, row).await
    }
}

fn request(delivery: Delivery) -> RequestRow {
    RequestRow {
        id: 9,
        requester: "harness".into(),
        request: Request::Http {
            service: HTTP.to_owned(),
            head: Head {
                method: Method::Get,
                target: "https://example.com/".to_owned(),
                headers: Vec::new(),
            },
            body: Vec::new(),
        },
        delivery,
        node: vec![7; 32],
        made: 1,
        expiry: u64::MAX,
    }
}

struct Server {
    media: &'static str,
    sends: Box<dyn Fn(usize) -> Option<Vec<u8>>>,
    /// What refuses the host call that comes after this many of the request were answered.
    refuses: Option<(usize, Refuses)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Refuses {
    Chain,
    Server,
}

impl Refuses {
    fn with(self) -> Error {
        match self {
            Refuses::Chain => Error::new(code::STALE, "the row it was sent for is gone"),
            Refuses::Server => Error::new(code::WRONG_STATE, "the connection closed"),
        }
    }
}

/// The host of a node that is to answer `row`, which it reads for as long as it is open.
fn node(row: &RequestRow, open: Rc<Cell<bool>>) -> MockHost {
    let host = MockHost::default();
    let call = halo_queue::Call {
        id: row.id,
        requester: row.requester.clone(),
        ask: Vec::new(),
        node: row.node.clone(),
        delivery: row.delivery.clone(),
        assigned: row.made,
    };
    let held = (CALLS.key(&row.id), abi::encode(&(call, 1u64)));
    let rows: program::Sibling = Box::new(move |_, asked| {
        let asked: abi::Scan = abi::decode(asked).unwrap();
        let (key, value) = held.clone();
        let row = (open.get() && asked.admits(&key)).then_some(Row { key, value });
        let rows = row.into_iter().collect();
        Ok(abi::encode(&Rows { rows, next: None }))
    });
    host.borrow_mut()
        .siblings
        .insert(egress::PROGRAM.into(), rows);
    host
}

fn sent(row: &RequestRow, server: &Server) -> (Vec<Op>, usize) {
    let open = Rc::new(Cell::new(true));
    let host = node(row, open.clone());
    let mut heard = 0;
    let env = || MockHost::env(egress::PROGRAM);
    let mut step = start::<Sends>(host.exec(env()), &abi::encode(row));
    let (mut ops, mut pieces) = (Vec::new(), 0);
    loop {
        let parked = match step {
            Step::Done(done) => {
                done.unwrap();
                return (ops, pieces);
            }
            Step::Parked(parked) => parked,
        };
        let calls = host.take_calls();
        let [asked] = calls.as_slice() else {
            panic!("{calls:?}");
        };
        let of_the_request = asked.target != SUBMIT;
        let refuses = (server.refuses).filter(|(after, _)| of_the_request && *after == heard);
        heard += usize::from(of_the_request);
        if let Some((_, refuses)) = refuses {
            open.set(refuses != Refuses::Chain);
            step = resume(parked, env(), asked.ticket, Err(refuses.with()));
            continue;
        }
        let answer = match asked.target.as_str() {
            HTTP_WHILE => abi::encode(&Opened {
                status: 200,
                headers: vec![("content-type".to_owned(), server.media.to_owned())],
                stream: 1,
            }),
            HTTP_NEXT => {
                let piece = (server.sends)(pieces);
                pieces += usize::from(piece.is_some());
                abi::encode(&piece)
            }
            SUBMIT => {
                let (_, op): (String, Vec<u8>) = abi::decode(&asked.payload).unwrap();
                ops.push(abi::decode(&op).unwrap());
                Vec::new()
            }
            other => panic!("a request sent over http asks its halo for no {other}"),
        };
        step = resume(parked, env(), asked.ticket, Ok(answer));
    }
}

#[test]
fn an_answer_is_read_piece_by_piece_and_comes_back_whole() {
    let server = Server {
        media: "text/plain",
        sends: Box::new(|piece| [b"one ", b"two "].get(piece).map(|sent| sent.to_vec())),
        refuses: None,
    };
    let events = Delivery::Events { deliver: vec![1] };
    for delivery in [Delivery::Whole, events] {
        let (ops, _) = sent(&request(delivery), &server);
        let [
            Op::Answer {
                id: 9,
                answer: Answer::Output(output),
            },
        ] = ops.as_slice()
        else {
            panic!("{ops:?}");
        };
        let response: Response = abi::decode(output).unwrap();
        assert_eq!(
            (response.status, response.body),
            (200, b"one two ".to_vec())
        );
    }
}

#[test]
fn a_server_that_sends_without_end_is_read_no_further_than_a_block_carries() {
    const PIECE: usize = 1 << 20;
    let endless = |media| Server {
        media,
        sends: Box::new(|_| Some(vec![b'a'; PIECE])),
        refuses: None,
    };
    let events = || Delivery::Events { deliver: vec![1] };
    for (delivery, media) in [
        (Delivery::Whole, "text/html"),
        (events(), "text/html"),
        (events(), "text/event-stream"),
    ] {
        let (ops, pieces) = sent(&request(delivery), &endless(media));
        assert_eq!(pieces, BLOCK_BYTES / PIECE + 1);
        match ops.as_slice() {
            [
                Op::Answer {
                    answer: Answer::Failed(why),
                    ..
                },
            ] => assert!(why.contains("more than a block carries"), "{why}"),
            [
                Op::EndStream {
                    events: 0,
                    end: StreamEnd::Cut { reason },
                    ..
                },
            ] => assert_eq!(reason, EVENT_TOO_LONG),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_stream_whose_events_end_goes_on_past_what_a_block_carries() {
    let server = Server {
        media: "text/event-stream",
        sends: Box::new(|piece| {
            let more = piece < 3 * BLOCK_BYTES / (8 << 20);
            more.then(|| [vec![b'a'; 8 << 20], b"\n\n".to_vec()].concat())
        }),
        refuses: None,
    };
    let events = Delivery::Events { deliver: vec![1] };
    let (ops, _) = sent(&request(events), &server);
    let Some(Op::EndStream {
        events: 6,
        end: StreamEnd::Complete { status: 200, .. },
        ..
    }) = ops.last()
    else {
        panic!("a stream is cut only when one event has no end");
    };
}

#[test]
fn a_request_the_chain_ended_is_answered_by_nobody_and_one_its_server_broke_off_says_so() {
    let broken = |media, after, refuses| Server {
        media,
        sends: Box::new(|_| Some(b"data: x\n\n".to_vec())),
        refuses: Some((after, refuses)),
    };
    let events = || Delivery::Events { deliver: vec![1] };
    for (delivery, media, after, came) in [
        (Delivery::Whole, "text/plain", 0, 0),
        (Delivery::Whole, "text/plain", 2, 0),
        (events(), "text/event-stream", 0, 0),
        (events(), "text/event-stream", 2, 1),
    ] {
        let row = request(delivery);
        let (ops, _) = sent(&row, &broken(media, after, Refuses::Chain));
        assert_eq!(ops.len(), came, "{ops:?}");
        assert!(ops.iter().all(|op| matches!(op, Op::Events(_))), "{ops:?}");

        let (ops, _) = sent(&row, &broken(media, after, Refuses::Server));
        assert_eq!(ops.len(), came + 1, "{ops:?}");
        match ops.last() {
            Some(Op::Answer {
                answer: Answer::Failed(why),
                ..
            }) => assert_eq!(why, "the connection closed"),
            Some(Op::EndStream {
                end: StreamEnd::Cut { reason },
                ..
            }) => assert_eq!(reason, BROKEN),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_service_target_lands_under_its_base() {
    assert_eq!(
        joined("https://node.example/", "/v1/health"),
        "https://node.example/v1/health"
    );
    assert_eq!(
        joined("https://node.example/api", "/v1/health?x=1"),
        "https://node.example/api/v1/health?x=1"
    );
}

#[test]
fn hop_by_hop_headers_and_those_connection_names_stay_with_the_hop() {
    let headers = vec![
        ("Connection".to_owned(), "keep-alive, x-hop".to_owned()),
        ("x-hop".to_owned(), "1".to_owned()),
        ("transfer-encoding".to_owned(), "chunked".to_owned()),
        (
            "content-type".to_owned(),
            "text/event-stream; charset=utf-8".to_owned(),
        ),
    ];
    let kept = end_to_end(headers);
    assert_eq!(kept.len(), 1);
    assert!(event_stream(&kept[0]));
}

#[test]
fn a_streams_events_are_numbered_on_from_those_sent() {
    let events = numbered(9, 2, vec![b"x".to_vec(), b"y".to_vec()]);
    let seqs: Vec<(u64, u64)> = events.iter().map(|event| (event.id, event.seq)).collect();
    assert_eq!(seqs, [(9, 2), (9, 3)]);
}
