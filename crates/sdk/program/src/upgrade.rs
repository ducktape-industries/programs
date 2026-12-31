//! What [`Program::upgraded`](crate::Program::upgraded) is handed. Its `ctx` makes code need the
//! protocol version that calls it, and `lands_as_one` the one from which it lands in one block with
//! what it needs and what needs it; `may_wait` is for code that answers right until it is called.
use abi::BlobId;
use abi::version::Version;

use crate::ExecCtx;
use crate::since::leave;

pub struct Upgrade {
    ctx: ExecCtx,
    pub from: BlobId,
}

impl Upgrade {
    pub fn new(ctx: ExecCtx, from: BlobId) -> Upgrade {
        Upgrade { ctx, from }
    }

    pub fn ctx(&self) -> &ExecCtx {
        leave::<{ Version::Upgraded as u64 }>();
        &self.ctx
    }

    pub fn lands_as_one(&self) -> &ExecCtx {
        leave::<{ Version::AsOne as u64 }>();
        &self.ctx
    }

    pub fn may_wait(&self) -> &ExecCtx {
        &self.ctx
    }
}
