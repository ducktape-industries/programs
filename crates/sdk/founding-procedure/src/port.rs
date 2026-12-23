//! What the procedure asks of the node it runs on, as one call per request, and what it reads back;
//! and of the founder behind it, the language they read and the progress they are shown.

use std::future::Future;

use abi::founding::{Answer, Request, Step};

use crate::words::Tongue;

pub type Refused = String;

pub trait Port {
    fn call(&self, request: Request) -> impl Future<Output = Answer>;
    fn tongue(&self) -> Tongue;
    fn show(&self, progress: Vec<Step>);
}
