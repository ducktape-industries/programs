//! Installing the first protocol and extending it by the validators' existing vote.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, QueryCtx, decoded, invalid, is_name, not_found, wrong_state};
use abi::version::Version;
use valset_contract::protocol::{
    Activation, Adoption, CHANGES, CORES, Core, Founding, Import, LATEST, START, Start, Upgrade,
    after_opening, opening,
};

use crate::{Genesis, Motion, PROGRAM, rules};

pub(crate) fn found(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
    let founded =
        abi::decode::<(Genesis, Founding, BTreeMap<String, Vec<u8>>)>(params).or_else(|_| {
            abi::decode::<(Genesis, Founding)>(params)
                .map(|(genesis, founding)| (genesis, founding, BTreeMap::new()))
        });
    if let Ok((genesis, founding, settings)) = founded {
        if founding.epoch_length == 0 {
            return Err(invalid("the founding epoch length must be positive"));
        }
        rules::init(ctx, genesis)?;
        rules::found_on(ctx, &settings)?;
        START.put(ctx, &Start::Created(founding));
        return Ok(());
    }
    rules::init(ctx, decoded::<Genesis>(PROGRAM, "Genesis", params)?)
}

pub(crate) fn in_force(ctx: &QueryCtx, height: u64) -> Result<Option<Activation>, Error> {
    let mut version = Schedule::read(ctx)?.latest();
    while let Some(later) = version.filter(|version| version.from > height) {
        version = CHANGES
            .get(ctx, &later.from)?
            .map(|adoption| adoption.upgrade.previous);
    }
    Ok(version)
}

pub(crate) fn next_epoch(ctx: &QueryCtx, needed: Version) -> Result<u64, Error> {
    let Schedule::Recorded { epoch_length, .. } = Schedule::read(ctx)? else {
        return Err(wrong_state("the ledger has no initial protocol"));
    };
    let from = opening(ctx.env().height, epoch_length)
        .ok_or_else(|| invalid("the epoch must have a representable opening"))?;
    let closing = in_force(ctx, from.saturating_sub(1))?;
    let running = closing.map_or(0, |activation| activation.version);
    let needed = needed as u64;
    if running < needed {
        return Err(wrong_state(format!(
            "this takes protocol {needed}, and this epoch ends on protocol {running}"
        )));
    }
    Ok(from)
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

    fn latest(&self) -> Option<Activation> {
        match self {
            Self::Unrecorded => None,
            Self::Recorded { latest, .. } => Some(*latest),
        }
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

    pub(crate) fn binaries(&self, ctx: &QueryCtx, core: &Core) -> Result<(), Error> {
        let Self::Recorded { latest, .. } = self else {
            return Err(wrong_state("the ledger has no initial protocol"));
        };
        if core.version != latest.version {
            return Err(invalid(format!(
                "binaries are adopted for the latest protocol version, {}, not {}",
                latest.version, core.version
            )));
        }
        if core.platforms.is_empty() {
            return Err(invalid("a core names at least one platform"));
        }
        let mut named: Vec<&str> = Vec::new();
        for platform in &core.platforms {
            if !is_name(&platform.name) {
                return Err(invalid(format!(
                    "{:?} is no platform name: 1..=64 of [a-z0-9_-]",
                    platform.name
                )));
            }
            if named.contains(&platform.name.as_str()) {
                return Err(invalid(format!(
                    "platform {} is named twice",
                    platform.name
                )));
            }
            named.push(&platform.name);
            for binary in [&platform.node, &platform.halo] {
                let held = ctx
                    .blob_stat(binary.blob)
                    .is_some_and(|header| header.len == binary.len);
                if !held {
                    return Err(not_found(format!(
                        "{:?} of {} bytes ({}) is not held here: hold every binary before the vote",
                        binary.blob, binary.len, platform.name
                    )));
                }
            }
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

fn core_line(version: u64) -> String {
    format!("core/{version:020}/")
}

pub(crate) fn hold(ctx: &ExecCtx, core: Core) -> Result<(), Error> {
    let line = core_line(core.version);
    ctx.blob_release_lines(line.clone());
    for platform in &core.platforms {
        for binary in [&platform.node, &platform.halo] {
            let mut held = line.clone().into_bytes();
            held.extend(abi::encode(&binary.blob));
            ctx.blob_hold_on(binary.blob, held)?;
        }
    }
    CORES.put(ctx, &core.version, &core);
    Ok(())
}
