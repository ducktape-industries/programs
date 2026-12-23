//! One act of a person's that takes several ops: one `op.bulk` the network keeps whole or not at
//! all, and an only op as itself. A network at a protocol before `Version::Bulk` runs no `$bulk`: it
//! refuses the act whole, as it does an op to any program it does not run.
use abi::version::Version;

use crate::host::{Error, Host};
use crate::methods::{BulkStep, Bulked, Call, NamedSubmit, OpBulk, Submitted};

pub const BEGAN_AT_PROTOCOL: u64 = Version::Bulk as u64;

pub async fn send(host: &Host, steps: Vec<BulkStep>) -> Result<Bulked, Error> {
    match only_op(&steps) {
        Some(op) => host.ask::<NamedSubmit>(op).await.map(bulked),
        None => host.ask::<OpBulk>(steps).await,
    }
}

pub fn is_not_run_here(refused: &Error) -> bool {
    refused.code == ::error::code::UNKNOWN_PROGRAM && refused.message == abi::bulk::PROGRAM
}

fn only_op(steps: &[BulkStep]) -> Option<Call> {
    match steps {
        [only] if only.fills.is_empty() => Some(Call {
            target: only.target.clone(),
            body: only.body.clone(),
        }),
        _ => None,
    }
}

fn bulked(only: Submitted) -> Bulked {
    match only {
        Submitted::Applied {
            frame,
            until,
            output,
        } => Bulked::Applied {
            frame,
            until,
            outputs: vec![output],
        },
        Submitted::Refused {
            frame,
            until,
            refusal,
        } => Bulked::Refused {
            frame,
            until,
            step: 0,
            refusal,
        },
        Submitted::InDoubt { frame, until } => Bulked::InDoubt { frame, until },
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::task::{Context, Poll};

    use super::*;
    use crate::methods::{BulkFill, Method};
    use crate::wire::Request;

    const FRAME: [u8; 32] = [1; 32];

    fn step(body: u8) -> BulkStep {
        BulkStep {
            target: "shop".to_owned(),
            body: vec![body],
            fills: Vec::new(),
        }
    }

    fn sent(
        steps: Vec<BulkStep>,
        answer: impl Fn(&Request) -> Result<Vec<u8>, Error>,
    ) -> Result<Bulked, Error> {
        let host = Host::default();
        let mut act = Box::pin(send(&host, steps));
        let mut cx = Context::from_waker(futures::task::noop_waker_ref());
        assert!(act.as_mut().poll(&mut cx).is_pending());
        let asked = host.drain_outbox();
        let [request] = asked.as_slice() else {
            panic!("one act is one request: {asked:?}");
        };
        host.fulfill(request.id, answer(request), true);
        match act.as_mut().poll(&mut cx) {
            Poll::Ready(landed) => landed,
            Poll::Pending => panic!("the act has its answer"),
        }
    }

    #[test]
    fn several_ops_are_one_bulk_and_an_only_op_goes_as_itself() {
        let applied = Bulked::Applied {
            frame: FRAME,
            until: 9,
            outputs: vec![vec![7]],
        };
        let whole = sent(vec![step(1), step(2)], |request| {
            assert_eq!(request.kind, OpBulk::KIND);
            Ok(OpBulk::encode_reply(&applied))
        });
        assert_eq!(whole, Ok(applied.clone()));
        let only = sent(vec![step(1)], |request| {
            assert_eq!(request.kind, NamedSubmit::KIND);
            let call = NamedSubmit::decode_request(&request.payload).unwrap();
            assert_eq!((call.target.as_str(), call.body), ("shop", vec![1]));
            Ok(NamedSubmit::encode_reply(&Submitted::Applied {
                frame: FRAME,
                until: 9,
                output: vec![7],
            }))
        });
        assert_eq!(only, Ok(applied));
    }

    #[test]
    fn an_only_op_that_waits_for_a_fill_is_left_to_the_host_to_refuse() {
        let filled = BulkStep {
            fills: vec![BulkFill {
                step: 0,
                len: 1,
                at: 0,
            }],
            ..step(1)
        };
        let refusal = Error::new("malformed_request", "step 0 fills from step 0");
        let refused = sent(vec![filled], |request| {
            assert_eq!(request.kind, OpBulk::KIND);
            Err(refusal.clone())
        });
        assert_eq!(refused, Err(refusal.clone()));
    }

    #[test]
    fn only_the_bulk_itself_refused_as_an_unknown_program_is_not_run_here() {
        let unknown = |program: &str| Error::new(::error::code::UNKNOWN_PROGRAM, program);
        let refused = sent(vec![step(1), step(2)], |_| Err(unknown("$bulk")));
        assert!(is_not_run_here(&refused.unwrap_err()));
        assert!(!is_not_run_here(&unknown("shop")));
        assert!(!is_not_run_here(&Error::new("unauthorized", "$bulk")));
    }
}
