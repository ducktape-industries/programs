//! The `blobs` program's contract: core's `blob::contract`, whose ops, queries and rows a node
//! speaks too, under the name the program runs by here.
pub use blob::contract::{Bundle, Custody, Entry, Holding, Op, Query, Released, Reply, quorum};

pub const PROGRAM: &str = "blobs";

pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        ["Put", "Receipt", "Taken", "Release", "Index"]
    );
}
