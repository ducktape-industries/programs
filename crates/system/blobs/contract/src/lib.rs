//! The `blobs` program's contract: core's `blob::contract`, whose ops, queries and rows a node
//! speaks too, under the name the program runs by here.
pub use blob::contract::{
    Bundle, Custody, Entry, Holding, Op, Query, Released, Reply, quorum, storage,
};

use program::answers::{Answers, Said};

pub const PROGRAM: &str = "blobs";

macro_rules! each_answered_by_its_name {
    ($($name:ident)*) => {
        /// What answers each query, which core's own enum says of none.
        pub const ANSWERS: Answers<Query, Reply> = Answers {
            said: |query| {
                Some(match query {
                    $(Query::$name { .. } => Said {
                        route: concat!(stringify!($name), " ", stringify!($name)),
                        answers: |reply| matches!(reply, Reply::$name(_)),
                    },)*
                })
            },
            routes: concat!($(stringify!($name), " ", stringify!($name), "\n"),*).as_bytes(),
        };
    };
}

each_answered_by_its_name!(Held Bundle Storages Stowed Offers Stowage Readers);

pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(::program::abi::role::BLOBS);
    const ROUTES: &'static [u8] = ANSWERS.routes;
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
