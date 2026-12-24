//! What an agent put on the network for a file: once its own commit applies, files holds the chunks
//! it names with their paths, so harness ends the agent's custody of them, which no one else would.
use ::program::{AccountNumber, BlobId, Ctx, Error, QueryCtx};
use blob::contract::Op as Blobs;
use files_contract::{Change, Content, Op};

use crate::tools::Write;

pub(crate) fn chunks(ctx: &QueryCtx, writes: &[Write]) -> Result<Vec<BlobId>, Error> {
    let mut named = Vec::new();
    for write in writes {
        if !ctx.same_program(&write.target, files_contract::PROGRAM)? {
            continue;
        }
        let changes = match abi::decode(&write.payload) {
            Ok(
                Op::Commit { changes, .. }
                | Op::SealedCommit { changes, .. }
                | Op::PublishPersonal { changes, .. },
            ) => changes,
            Ok(_) | Err(_) => continue,
        };
        for change in changes {
            if let Change::Put {
                content: Content::Chunks { chunks, .. },
                ..
            } = change
            {
                named.extend(chunks);
            }
        }
    }
    Ok(named)
}

pub(crate) async fn end_custody(
    ctx: &Ctx,
    agent: AccountNumber,
    blobs: Vec<BlobId>,
) -> Result<(), Error> {
    if blobs.is_empty() {
        return Ok(());
    }
    let custody = ctx.env().role(abi::role::BLOBS)?.clone();
    let taken = abi::encode(&Blobs::Taken { blobs });
    let _ = ctx.carry_raw_as(agent, custody, taken).await;
    Ok(())
}
