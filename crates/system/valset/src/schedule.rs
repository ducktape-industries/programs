//! Installing the first protocol and extending it by the validators' existing vote.
use ::program::{Error, ExecCtx, QueryCtx, decoded, invalid, wrong_state};
use valset_contract::protocol::{
    Activation, Adoption, CHANGES, Founding, Import, LATEST, START, Start, Upgrade, after_opening,
};

use crate::{Genesis, Motion, PROGRAM, rules};

pub(crate) fn found(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
    if let Ok((genesis, founding)) = abi::decode::<(Genesis, Founding)>(params) {
        if founding.epoch_length == 0 {
            return Err(invalid("the founding epoch length must be positive"));
        }
        rules::init(ctx, genesis)?;
        START.put(ctx, &Start::Created(founding));
        return Ok(());
    }
    rules::init(ctx, decoded::<Genesis>(PROGRAM, "Genesis", params)?)
}

pub(crate) enum Schedule {
    Unrecorded,
    Recorded {
        latest: Activation,
        epoch_length: u64,
    },
}

impl Schedule {
    pub(crate) fn read(ctx: &QueryCtx) -> Result<Self, Error> {
        let Some(start) = START.get(ctx)? else {
            return Ok(Self::Unrecorded);
        };
        let latest = match LATEST.get(ctx)? {
            None => start.first(),
            Some(from) => CHANGES.get(ctx, &from)?.map(|entry| entry.upgrade.next),
        }
        .ok_or_else(|| wrong_state("the recorded protocol is missing its activation"))?;
        Ok(Self::Recorded {
            latest,
            epoch_length: start.founding().epoch_length,
        })
    }

    pub(crate) fn permits(
        &self,
        network: &[u8],
        height: u64,
        motion: &Motion,
    ) -> Result<(), Error> {
        match motion {
            Motion::ImportProtocol(proposal) => self.importing(network, height, proposal),
            Motion::Upgrade(change) => self.upgrading(height, change),
            _ => Ok(()),
        }
    }

    fn importing(&self, network: &[u8], height: u64, proposal: &Import) -> Result<(), Error> {
        if !matches!(self, Self::Unrecorded) {
            return Err(wrong_state("this ledger already has a protocol history"));
        }
        if proposal.network != network {
            return Err(invalid("the history belongs to a different network"));
        }
        if proposal.requested <= height {
            return Err(invalid("the first activation must be in the future"));
        }
        earliest(height, proposal.founding.epoch_length)?;
        let history = &proposal.history;
        let switches = [
            history.layout,
            history.reads,
            history.measured_depth,
            history.counted_depth,
            history.renamed,
            history.carrier,
            history.kernel,
            history.follows,
            history.calls_follow,
            history.preparation_responder.map(|entry| entry.from),
            history.read_responder.map(|entry| entry.from),
        ];
        if switches.into_iter().flatten().any(|from| from > height) {
            return Err(invalid("a history cannot schedule future changes"));
        }
        Ok(())
    }

    fn upgrading(&self, height: u64, upgrade: &Upgrade) -> Result<(), Error> {
        let Self::Recorded {
            latest,
            epoch_length,
        } = self
        else {
            return Err(wrong_state("the ledger has no initial protocol"));
        };
        if *latest != upgrade.previous {
            return Err(wrong_state("the motion must extend the latest decision"));
        }
        if height < latest.from {
            return Err(wrong_state("the last decision is not active yet"));
        }
        if upgrade.next.version <= latest.version {
            return Err(invalid("the protocol version must advance"));
        }
        let first = earliest(height, *epoch_length)?;
        if upgrade.next.from < first {
            return Err(invalid(format!(
                "the first possible activation is block {first}"
            )));
        }
        Ok(())
    }
}

fn earliest(at: u64, epoch_length: u64) -> Result<u64, Error> {
    after_opening(at, epoch_length)
        .ok_or_else(|| invalid("the epoch must have a representable opening and following block"))
}

pub(crate) fn import(ctx: &ExecCtx, proposal: Box<Import>) {
    START.put(
        ctx,
        &Start::Imported {
            at: ctx.env().height,
            proposal,
        },
    );
}

pub(crate) fn adopt(ctx: &ExecCtx, upgrade: Upgrade) {
    let adoption = Adoption {
        at: ctx.env().height,
        upgrade,
    };
    CHANGES.put(ctx, &upgrade.next.from, &adoption);
    LATEST.put(ctx, &upgrade.next.from);
}
