//! The `egress` trait: an HTTP request to the world outside the network, and its answer.
use std::future::Future;

use abi::BlobId;
use abi::role::halo::http::{Head, Response};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use pending_trait::Delivery;
use program::awaiting::Root;
use program::within::{Nothing, wait};
use program::{Ctx, Error, QueryCtx};

program::within!("egress");

/// The service that is the whole web: its target is a URL.
pub const WEB: &str = "http";

/// One request. It is sent once, and answered with the `Response` however it is delivered: a stream's
/// events carry the body, and the answer that ends it none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Request {
    /// Whom it goes to: a name the network registered, or `WEB`.
    pub service: String,
    pub head: Head,
    /// Parts joined in order.
    pub body: Vec<BlobId>,
    pub delivery: Delivery,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Request(Request) = 0,
}

pub type Query = Nothing;
pub type Reply = Nothing;

pub trait Egress {
    fn request(ctx: &Ctx, request: Request) -> impl Future<Output = Result<(), Error>> + 'static;
}

pub fn take<T: Egress>(ctx: &Ctx, op: Op) -> Root {
    match op {
        Op::Request(request) => Box::pin(T::request(ctx, request)),
    }
}

pub fn answer<T: Egress>(_: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {}
}

/// Sends a request and waits for its answer, however many blocks that takes.
pub async fn request(ctx: &Ctx, request: Request) -> Result<Response, Error> {
    let answer = wait(ctx, &Op::Request(request)).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
