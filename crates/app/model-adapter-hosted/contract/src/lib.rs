//! The contract of the adapter of AI companies whose service is called alike: it takes no op and answers
//! no query of its own. What is asked of it is the `model-adapter` trait's.

/// What its code goes by where it stands for no company. No network runs it under this name: it runs once
/// for each company, as `model-adapter-<the company's word>`.
pub const PROGRAM: &str = "ducktape-industries/model-adapter-hosted";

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
