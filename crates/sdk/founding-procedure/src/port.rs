//! What the procedure asks of the node, as one call per request, and what it reads back.

use std::future::Future;

use abi::founding::{Answer, Request, Step};

pub type Refused = String;

/// The node the procedure runs on: one call per request, and the progress a person sees.
pub trait Port {
    fn call(&self, request: Request) -> impl Future<Output = Answer>;
    fn show(&self, progress: Vec<Step>);
}
