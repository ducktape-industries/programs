//! Installing the first protocol and extending it by the validators' existing vote.
use std::collections::BTreeMap;

use ::program::{
    Error, ExecCtx, QueryCtx, Reply, decoded, invalid, is_name, not_found, wrong_state,
};
use abi::version::Version;
use store::Item;
use valset_contract::Adopted;
use valset_contract::protocol::{
    Activation, Adoption, CHANGES, CORES, Core, Founding, Import, LATEST, Platform, START, Source,
    Start, Upgrade, after_opening, opening,
};

use crate::announced::announce;
use crate::{CoreUpdate, Genesis, Motion, Op, Open, PROGRAM, Runs, rules, turns};

/// Set while a `CoreUpdate` is the last decision, so that no `Core` left open replaces its binaries.
pub(crate) const UPDATED: Item<bool> = Item::new("protocol/updated");
pub(crate) const DECISIONS: Item<u64> = Item::new("protocol/decisions");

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
        decisions: u64,
        updated: bool,
    },
}

pub(crate) fn decisions(ctx: &QueryCtx) -> Result<u64, Error> {
    Ok(DECISIONS.get(ctx)?.unwrap_or_default())
}

fn decided(ctx: &ExecCtx) -> Result<(), Error> {
    DECISIONS.put(ctx, &(decisions(ctx)? + 1));
    Ok(())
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
            decisions: decisions(ctx)?,
            updated: UPDATED.get(ctx)?.unwrap_or_default(),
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
            Motion::Upgrade(change) | Motion::UpgradeVouched(change) => {
                self.upgrading(height, change)
            }
            Motion::Core(core) => self.naming(core.version),
            Motion::CoreUpdate(update) => self.updating(height, asked(update)?.previous),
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

    fn naming(&self, version: u64) -> Result<(), Error> {
        let Self::Recorded {
            latest, updated, ..
        } = self
        else {
            return Err(wrong_state("the ledger has no initial protocol"));
        };
        if version != latest.version {
            return Err(invalid(format!(
                "binaries are adopted for the latest protocol version, {}, not {version}",
                latest.version
            )));
        }
        if *updated {
            return Err(wrong_state(
                "a core update chose what the nodes run: another core update replaces it",
            ));
        }
        Ok(())
    }

    fn updating(&self, height: u64, previous: u64) -> Result<(), Error> {
        self.settled(height)?;
        let follows_the_latest =
            matches!(self, Self::Recorded { decisions, .. } if *decisions == previous);
        if !follows_the_latest {
            return Err(wrong_state(
                "the network decided what its nodes run since this vote opened: read Decisions and vote anew",
            ));
        }
        Ok(())
    }

    fn settled(&self, height: u64) -> Result<(Activation, u64), Error> {
        let Self::Recorded {
            latest,
            epoch_length,
            ..
        } = self
        else {
            return Err(wrong_state("the ledger has no initial protocol"));
        };
        if height < latest.from {
            return Err(wrong_state("the last decision is not active yet"));
        }
        Ok((*latest, *epoch_length))
    }

    fn upgrading(&self, height: u64, upgrade: &Upgrade) -> Result<(), Error> {
        let Self::Recorded { latest, .. } = self else {
            return Err(wrong_state("the ledger has no initial protocol"));
        };
        if *latest != upgrade.previous {
            return Err(wrong_state("the motion must extend the latest decision"));
        }
        let (latest, epoch_length) = self.settled(height)?;
        if upgrade.next.version <= latest.version {
            return Err(invalid("the protocol version must advance"));
        }
        let first = earliest(height, epoch_length)?;
        if upgrade.next.from < first {
            return Err(invalid(format!(
                "the first possible activation is block {first}"
            )));
        }
        Ok(())
    }
}

pub(crate) fn held(ctx: &QueryCtx, platforms: &[Platform]) -> Result<(), Error> {
    if platforms.is_empty() {
        return Err(invalid("a core names at least one platform"));
    }
    let mut named: Vec<&str> = Vec::new();
    for platform in platforms {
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
                    "blob {} of {} bytes ({}) is not held here: hold every binary before the vote",
                    abi::hex(binary.blob.digest()),
                    binary.len,
                    platform.name
                )));
            }
        }
    }
    Ok(())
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

pub(crate) fn adopt(ctx: &ExecCtx, upgrade: Upgrade) -> Result<(), Error> {
    goes_on(ctx, &upgrade)?;
    let adoption = Adoption {
        at: ctx.env().height,
        upgrade,
    };
    CHANGES.put(ctx, &upgrade.next.from, &adoption);
    LATEST.put(ctx, &upgrade.next.from);
    UPDATED.remove(ctx);
    decided(ctx)
}

pub(crate) fn asked(update: &Open<CoreUpdate>) -> Result<CoreUpdate, Error> {
    update
        .read()
        .ok_or_else(|| invalid("the core update does not read"))
}

pub(crate) fn update(ctx: &ExecCtx, update: &Open<CoreUpdate>) -> Result<(), Error> {
    let CoreUpdate {
        platforms, source, ..
    } = asked(update)?;
    let (latest, _) = Schedule::read(ctx)?.settled(ctx.env().height)?;
    let version = latest.version;
    choose(ctx, Core { version, platforms }, source.0)?;
    UPDATED.put(ctx, &true);
    Ok(())
}

fn goes_on(ctx: &ExecCtx, upgrade: &Upgrade) -> Result<(), Error> {
    let (from, version) = (upgrade.previous.version, upgrade.next.version);
    let Some(core) = CORES.get(ctx, &from)? else {
        return turns::go_on(ctx, None);
    };
    let executes_it = executes(&core, &rules::validators_run(ctx)?).is_some_and(|it| it >= version);
    if !executes_it {
        return turns::go_on(ctx, None);
    }
    hold(ctx, &Core { version, ..core })?;
    ctx.blob_release_lines(core_line(from));
    turns::go_on(ctx, Some(version))
}

fn executes(core: &Core, validators: &[Option<Runs>]) -> Option<u64> {
    validators
        .iter()
        .flatten()
        .filter(|told| turns::runs(core, told))
        .map(|told| told.protocol)
        .min()
}

fn core_line(version: u64) -> String {
    format!("core/{version:020}/")
}

pub(crate) fn choose(ctx: &ExecCtx, core: Core, source: Option<Open<Source>>) -> Result<(), Error> {
    hold(ctx, &core)?;
    decided(ctx)?;
    turns::begin(ctx, &core, source)?;
    announce(ctx, &Adopted::Core(core));
    Ok(())
}

fn hold(ctx: &ExecCtx, core: &Core) -> Result<(), Error> {
    let line = core_line(core.version);
    ctx.blob_release_lines(line.clone());
    for platform in &core.platforms {
        for binary in [&platform.node, &platform.halo] {
            let mut held = line.clone().into_bytes();
            held.extend(abi::encode(&binary.blob));
            ctx.blob_hold_on(binary.blob, held)?;
        }
    }
    CORES.put(ctx, &core.version, core);
    Ok(())
}

pub(crate) fn lapses(ctx: &ExecCtx, motion: &Motion) -> Result<(), Error> {
    let height = match motion {
        Motion::Upgrade(upgrade) | Motion::UpgradeVouched(upgrade) => upgrade.next.from,
        Motion::ImportProtocol(proposal) => proposal.requested,
        _ => return Ok(()),
    };
    let lapse = scheduler_contract::Op::Schedule {
        height,
        target: ctx.env().program.clone(),
        payload: abi::encode(&Op::Lapse),
    };
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    ctx.emit(scheduler, &lapse, Reply::Wanted);
    Ok(())
}
