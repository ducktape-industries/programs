//! The `sidebar` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.

pub const PROGRAM: &str = "ducktape-industries/sidebar";
pub const ROLE: &str = "sidebar";

pub type Op = ();
pub type Query = ();
pub type Reply = ();

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(ROLE);
}
