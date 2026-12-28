//! What the procedure asks of the node it runs on, as one call per request, and what it reads back;
//! and the progress the founder behind it is shown.

use std::future::Future;

use abi::founding::{Answer, Request, Step};

pub type Refused = String;

pub trait Port {
    fn call(&self, request: Request) -> impl Future<Output = Answer>;
    fn show(&self, progress: Vec<Step>);
}
