//! The `blobs` program's contract: core's `blob::contract`, whose ops, queries and rows a node
//! speaks too, under the name the program runs by here.
pub use blob::contract::{
    Bundle, Custody, Entry, Holding, Op, Query, Released, Reply, quorum, storage,
};

pub const PROGRAM: &str = "blobs";

pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(::program::abi::role::BLOBS);
    const RETURNS: &'static [::program::schema::Return] = &[
        ::program::schema::returns::<u64>("Put"),
        ::program::schema::returns::<u64>("Taken"),
        ::program::schema::returns::<Released>("Release"),
        ::program::schema::returns::<bool>("Index"),
    ];
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Put", "Receipt", "Taken", "Release", "Index", "List", "Unlist", "Copies", "Stow",
            "Stand", "Offer"
        ]
    );
}
