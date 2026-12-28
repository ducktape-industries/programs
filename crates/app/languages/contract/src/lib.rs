//! The `languages` program's contract: it takes no op and answers nothing. What it says to an app is the custom
//! sections of its code, whose shape is the app's own (its `grammars/README.md`).

pub const PROGRAM: &str = "ducktape-industries/languages";
pub const ROLE: &str = "languages";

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
