//! What a sender hands the relay: a page of wakes as one batch, its header signed apart from the
//! body. The shapes are push-contract's, which the relay links; checking them is the relay's.
use program::QueryCtx;
pub use push_contract::{Authority, Class, End, Header, PURPOSE, Path, Receipt, Signed, Wake};

use crate::Key;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub path: Path,
    pub destination: Key,
    pub sequence: u64,
    pub wakes: Vec<Wake>,
}

impl Batch {
    pub fn parts(self, ctx: &QueryCtx) -> (Header, Vec<u8>) {
        let body = abi::encode(&self.wakes);
        let header = Header {
            path: self.path,
            destination: self.destination,
            sequence: self.sequence,
            bytes: body.len() as u64,
            digest: ctx.sha256(body.as_slice()),
        };
        (header, body)
    }
}
