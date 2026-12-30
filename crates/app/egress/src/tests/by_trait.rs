//! egress asked by its traits alone: a request as the `egress` trait says one, and an op of its own
//! sent on by a program that knows no more of it than the name it gives it.
use ::program::within::Sealed;

use super::*;

const NAME: &[u8] = b"call 7";

fn raw(chain: &MockChain, op: &Sealed) {
    let raw = Ask::Raw(op.clone().bytes());
    let someone = Origin::Signed(STRANGER.to_vec());
    chain.submit(someone, ASKER, &raw).unwrap();
}

fn named() -> Delivery {
    Delivery::Named {
        name: NAME.to_vec(),
    }
}

#[test]
fn a_request_by_the_trait_goes_out_as_one_of_its_own_and_is_answered() {
    let chain = chain();
    runs_egress(&chain, ADA);
    let Request::Http {
        service,
        head,
        body,
    } = http_request(HTTP, "https://ducktape.example/", Vec::new())
    else {
        panic!("a request to the web")
    };
    let asked = egress_trait::Request {
        service: service.clone(),
        head: head.clone(),
        body: body.clone(),
        delivery: Delivery::Whole,
    };
    raw(
        &chain,
        &Sealed::of::<egress_trait::Op>(&egress_trait::Op::Request(asked)),
    );
    let row = request_row(&chain, 1).expect("it waits for its node");
    let sent = Request::Http {
        service,
        head,
        body,
    };
    assert_eq!(row.request, sent);
    let node = row.node.try_into().unwrap();
    chain.at(2, 0);
    answer(&chain, node, 1, Answer::Output(b"page".to_vec())).unwrap();
    assert_eq!(answers(&chain), [Ok(b"page".to_vec())]);
}

#[test]
fn a_program_that_sends_an_op_on_names_it_and_stops_it_without_reading_it() {
    let chain = chain();
    runs_egress(&chain, ADA);
    let op = |delivery| {
        abi::encode(&Op::Request {
            request: http_request(HTTP, "https://ducktape.example/", Vec::new()),
            delivery,
            wait: None,
        })
    };
    let names = |op: Vec<u8>| {
        let asked = Sealed::of::<pending_trait::Op>(&pending_trait::Query::Names { op });
        let pending_trait::Reply::Names(names) = chain.query(PROGRAM, &asked).unwrap();
        names
    };
    let streams = op(Delivery::Events {
        deliver: vec![heard_tag()],
    });
    assert!(!names(streams), "a stream has its deliver for a name");
    assert!(!names(abi::encode(&Op::CarryOn)), "it ends in its block");
    assert!(!names(b"no op".to_vec()));

    let whole = op(Delivery::Whole);
    assert!(names(whole.clone()));
    let sent = pending_trait::Op::Named {
        name: NAME.to_vec(),
        op: whole,
    };
    raw(&chain, &Sealed::of::<pending_trait::Op>(&sent));
    assert_eq!(request_row(&chain, 1).unwrap().delivery, named());

    raw(&chain, &pending_trait::withdrawal(named()));
    let [stopped, withdrawn] = answers(&chain).try_into().unwrap();
    assert_eq!(withdrawn.unwrap_err().code.as_str(), WITHDRAWN);
    assert!(stopped.is_ok());
    assert_eq!(request_row(&chain, 1), None);
}
