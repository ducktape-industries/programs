//! The contract of Google's Antigravity's adapter: it takes no op and answers no query of its own. What is asked of
//! it is the `acp-adapter` trait's.

pub const PROGRAM: &str = "ducktape-industries/acp-adapter-antigravity";

pub type Op = ::program::within::Nothing;
pub type Query = ();
pub type Reply = ();

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
}
