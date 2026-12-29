//! For the tests of a program that calls the trait: what it told, and whom each address it asked for
//! is kept for, answered without a program that arranges anything.
use program::implements::Called;

use crate::{AccountNumber, Op, Query, Reply};

pub fn told(payload: &[u8]) -> Op {
    Called::opened::<Op, Op>(payload).expect("the hierarchy role is told by its trait")
}

pub fn kept(request: &[u8], keeper: impl Fn(&str) -> Option<AccountNumber>) -> Vec<u8> {
    let Some(Query::Kept { addresses }) = Called::opened::<Op, Query>(request) else {
        panic!("the hierarchy role is asked by its trait whom a resource is kept for");
    };
    let kept = addresses.iter().map(|address| keeper(address)).collect();
    abi::encode(&Reply::Kept(kept))
}
