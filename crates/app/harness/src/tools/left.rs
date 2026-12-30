//! What a call's writes leave in the network's files, as the program that keeps them says before they
//! are sent: a text an agent or the network is run from is judged first and what it comes to is told,
//! and blobs an op names are files' own once it applies, so the agent's custody of them ends, which no
//! one else would end.
use ::program::{AccountNumber, BlobId, Ctx, Error, QueryCtx};
use blob::contract::Op as Blobs;
use files_trait::{Left, What};

use super::Write;
use crate::written::Written;

#[derive(Default)]
pub(crate) struct Leaves {
    texts: Vec<(String, String)>,
    blobs: Vec<BlobId>,
}

impl Leaves {
    pub(crate) fn of(ctx: &QueryCtx, writes: &[Write]) -> Result<Leaves, Error> {
        let mut leaves = Leaves::default();
        let Some(files) = files_trait::seated(ctx) else {
            return Ok(leaves);
        };
        for write in writes {
            if !ctx.same_program(&write.target, &files)? {
                continue;
            }
            for Left { path, what } in files_trait::leaves(ctx, &write.payload)? {
                match what {
                    What::Text(text) => leaves.texts.push((path, text)),
                    What::Blobs(blobs) => leaves.blobs.extend(blobs),
                }
            }
        }
        Ok(leaves)
    }

    /// The file by which a text among them is judged beside the text itself. A frame takes it before it
    /// writes, since the copy harness has is what agents were last told from.
    pub(crate) fn judged_by(&self, ctx: &QueryCtx) -> Result<Option<String>, Error> {
        match self.texts.is_empty() {
            true => Ok(None),
            false => crate::network_context::manifest(ctx),
        }
    }

    /// Refused where the agent would stop itself, else what the texts come to where they are a file an
    /// agent or the network is run from.
    pub(crate) fn come_to(
        &self,
        ctx: &QueryCtx,
        agent: AccountNumber,
    ) -> Result<Option<String>, Error> {
        let mut said = Vec::new();
        for (path, text) in &self.texts {
            let written = Written {
                by: agent,
                path,
                text,
            };
            written.keeps_its_writer_running(ctx)?;
            said.extend(written.comes_to(ctx)?);
        }
        Ok((!said.is_empty()).then(|| said.join(". ")))
    }

    pub(crate) async fn end_custody(self, ctx: &Ctx, agent: AccountNumber) -> Result<(), Error> {
        let Leaves { blobs, .. } = self;
        if blobs.is_empty() {
            return Ok(());
        }
        let custody = ctx.env().role(abi::role::BLOBS)?.clone();
        let taken = abi::encode(&Blobs::Taken { blobs });
        let _ = ctx.carry_raw_as(agent, custody, taken).await;
        Ok(())
    }
}
