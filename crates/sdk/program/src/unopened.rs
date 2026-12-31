//! What an op asks outside the block: a query one validator answers through `$reads`, where a query reads what
//! no block may. An answer that must be true is checked against what the chain keeps.
use abi::role::reads;
use borsh::{BorshDeserialize, BorshSerialize};

use crate::awaiting::Answer;
use crate::kernel::{error_from, read_line};
use crate::{BlobId, Ctx, Error, ExecCtx, ProgramId, Ticket, not_found};

/// An answer given outside the block and not opened yet, held for the run until it is opened or dropped. A run
/// is kept whole each time it waits, with all it holds, so one that waits for several answers holds each like
/// this and opens them once it waits for nothing: what it opened before, it would be kept with again and again.
pub struct Unopened {
    exec: ExecCtx,
    ticket: Ticket,
    blob: BlobId,
}

impl Unopened {
    pub fn open(self) -> Answer {
        let answer = self.exec.blob_get(self.blob);
        let answer = answer
            .ok_or_else(|| not_found("the answer read outside the block is no longer held"))?;
        Ok(answer.body)
    }

    pub fn read<R: BorshDeserialize>(self) -> Result<R, Error> {
        abi::decode(&self.open()?).map_err(error_from)
    }
}

impl Drop for Unopened {
    fn drop(&mut self) {
        self.exec.blob_release_lines(read_line(self.ticket));
    }
}

impl Ctx {
    pub async fn query_outside<Q: BorshSerialize, R: BorshDeserialize>(
        &self,
        target: impl Into<ProgramId>,
        query: &Q,
    ) -> Result<R, Error> {
        self.unopened(target, abi::encode(query)).await?.read()
    }

    pub async fn unopened(
        &self,
        target: impl Into<ProgramId>,
        query: impl Into<Vec<u8>>,
    ) -> Result<Unopened, Error> {
        let asked = reads::Op::Read {
            target: target.into(),
            query: query.into(),
        };
        let mut reading = self.call_raw(reads::PROGRAM, abi::encode(&asked));
        let ticket = reading.ticket()?;
        let answered = reading.await?;
        let read: reads::Read = abi::decode(&answered).map_err(error_from)?;
        Ok(Unopened {
            exec: self.again(),
            ticket,
            blob: read.entry.id,
        })
    }
}
