//! What the network uses of each computer that takes runs, as the computer's placed code says it
//! (`Op::Uses`): the last word of each, with its averages of CPUs, and what the last runs that ended there
//! had used. Its owner's limit isn't kept here: halo has it (`Lent`).
use ::program::{Error, ExecCtx, QueryCtx, invalid, unauthorized};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use contract::{
    ComputerUse, Disk, ENDED_KEPT, EndedRun, InUse, Outcome, RunInUse, RunUse, TOLD_EVERY,
    label_of, toolchain_of,
};
use store::{Map, PageRequest, PageResponse};

use crate::{Asking, DISKS};

pub const USES: Map<Vec<u8>, Use> = Map::new("uses/");
pub const ENDED_RUNS: Map<Vec<u8>, Vec<Open<EndedRun>>> = Map::new("ended_runs/");
/// The chain's time as a run was handed to its computer, until the run is over.
pub const HANDED_AT: Map<u64, u64> = Map::new("handed_at/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Use {
    /// The block it was said in.
    pub at: u64,
    /// The key the computer goes by in every figure.
    pub computer: Vec<u8>,
    pub pace: Option<Pace>,
    pub cpu_us: Option<u64>,
    pub memory: Option<u64>,
    pub files_read: Option<u64>,
    pub disk: Option<u64>,
    pub disk_room: Option<u64>,
    /// Every run that goes on there, one its computer has yet to say anything of too.
    pub runs: Vec<Going>,
}

impl Use {
    fn run(&self, id: u64, assigned: u64) -> Option<&Going> {
        (self.runs.iter()).find(|run| (run.id, run.assigned) == (id, assigned))
    }

    /// Whether `used` was counted before the word this row holds and landed after it. A halo's count only
    /// grows while the halo goes on, so a lower one is that, unless its computer had read this very word
    /// before it counted: then its halo has begun again from nothing.
    fn is_newer_than(&self, used: &InUse) -> bool {
        let last = self.pace.as_ref().map(|pace| pace.cpu_us);
        let is_lower = (used.cpu_us.zip(last)).is_some_and(|(now, last)| now < last);
        is_lower & (used.after.0 != Some(self.at))
    }
}

/// A run that goes on, and what was seen of it so far.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Going {
    pub id: u64,
    pub assigned: u64,
    /// None until its CPU time is read for the first time.
    pub pace: Option<Pace>,
    pub memory: Option<u64>,
    pub files_read: Option<u64>,
    pub memory_seen: Option<u64>,
    /// How many times its computer spoke of it, and how many other runs went on there, added up.
    pub said: u64,
    pub others: u64,
}

/// A count of CPU time that grows, and the average number of CPUs between two readings of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Pace {
    /// Where the average that is made next begins: its block, its time and the count then.
    pub from: u64,
    pub time: u64,
    pub counted: u64,
    /// The newest reading.
    pub cpu_us: u64,
    pub cpus: Option<u64>,
}

impl Pace {
    fn from(height: u64, time: u64, cpu_us: u64) -> Pace {
        Pace {
            from: height,
            time,
            counted: cpu_us,
            cpu_us,
            cpus: None,
        }
    }

    fn told(self, ctx: &QueryCtx, cpu_us: u64) -> Pace {
        let (height, time) = (ctx.env().height, ctx.env().time);
        if cpu_us < self.cpu_us {
            return self;
        }
        let ms = time.saturating_sub(self.time);
        let is_due = (height >= self.from.saturating_add(TOLD_EVERY)) & (ms > 0);
        if !is_due {
            return Pace { cpu_us, ..self };
        }
        let us_a_hundredth = ms.saturating_mul(10);
        Pace {
            cpus: Some((cpu_us - self.counted) / us_a_hundredth),
            ..Pace::from(height, time, cpu_us)
        }
    }
}

impl Going {
    fn begun(id: u64, assigned: u64) -> Going {
        Going {
            id,
            assigned,
            pace: None,
            memory: None,
            files_read: None,
            memory_seen: None,
            said: 0,
            others: 0,
        }
    }

    /// It had used nothing as it was handed over, so its first average reaches back to then.
    fn first_read(&self, ctx: &QueryCtx, cpu_us: u64) -> Result<Pace, Error> {
        let handed = HANDED_AT.get(ctx, &self.id)?;
        Ok(match handed {
            Some(time) => Pace::from(self.assigned, time, 0).told(ctx, cpu_us),
            None => Pace::from(ctx.env().height, ctx.env().time, cpu_us),
        })
    }

    fn told(self, ctx: &QueryCtx, run: &RunInUse, others: u64) -> Result<Going, Error> {
        let pace = match (&self.pace, run.cpu_us) {
            (Some(pace), Some(cpu_us)) => Some(pace.clone().told(ctx, cpu_us)),
            (None, Some(cpu_us)) => Some(self.first_read(ctx, cpu_us)?),
            (pace, None) => pace.clone(),
        };
        Ok(Going {
            pace,
            memory: run.memory,
            files_read: run.files_read,
            memory_seen: self.memory_seen.max(run.memory),
            said: self.said + 1,
            others: self.others + others,
            ..self
        })
    }

    fn uses(&self) -> RunUse {
        let pace = self.pace.as_ref();
        RunUse {
            id: self.id,
            cpus: pace.and_then(|pace| pace.cpus),
            cpu_us: pace.map(|pace| pace.cpu_us),
            memory: self.memory,
            files_read: self.files_read,
        }
    }

    /// What there is to say of it once it has ended.
    fn left(&self, ended: &mut EndedRun) {
        if self.said == 0 {
            return;
        }
        ended.cpu_us = self.pace.as_ref().map(|pace| pace.cpu_us);
        ended.memory = self.memory_seen;
        ended.others = Some(self.others * 100 / self.said);
    }
}

/// Takes in what the computer that signed says of itself.
pub(crate) fn said(ctx: &ExecCtx, used: &Open<InUse>) -> Result<(), Error> {
    let node = computer_of_compute(ctx)?;
    let used = (used.read()).ok_or_else(|| invalid("what is in use does not read as that"))?;
    let was = USES.get(ctx, &node)?;
    let newer = was.clone().filter(|was| was.is_newer_than(&used));
    let told: Vec<RunInUse> = used.runs.iter().filter_map(Open::read).collect();
    let page = PageRequest {
        after: None,
        limit: None,
    };
    let calls = halo_queue::pending_calls(ctx, &node, &page)?.items;
    let mut runs = Vec::with_capacity(calls.len());
    for call in &calls {
        let known = was.as_ref().and_then(|was| was.run(call.id, call.assigned));
        let run = match known {
            Some(run) => run.clone(),
            None => Going::begun(call.id, call.assigned),
        };
        let now = (told.iter()).find(|now| (now.id, now.assigned) == (call.id, call.assigned));
        runs.push(match now.filter(|_| newer.is_none()) {
            Some(now) => run.told(ctx, now, calls.len() as u64 - 1)?,
            None => run,
        });
    }
    last_seen(ctx, &node, &told, was.as_ref(), &runs)?;
    let at = ctx.env().height;
    if let Some(newer) = newer {
        USES.put(ctx, &node, &Use { at, runs, ..newer });
        return Ok(());
    }
    if let Some(free) = used.disk_free {
        disk_free(ctx, &node, free);
    }
    let now = Use {
        at,
        computer: halo_queue::computer_of(ctx, &node)?,
        pace: used
            .cpu_us
            .map(|cpu_us| pace(ctx, was.as_ref(), &runs, cpu_us)),
        cpu_us: grown(was.as_ref(), used.cpu_us),
        memory: used.memory,
        files_read: used.files_read,
        disk: used.disk,
        disk_room: used.disk_room,
        runs,
    };
    USES.put(ctx, &node, &now);
    Ok(())
}

/// A computer that ran nothing said nothing either, so no average reaches back over that.
fn pace(ctx: &QueryCtx, was: Option<&Use>, runs: &[Going], cpu_us: u64) -> Pace {
    let went_on = was.filter(|was| !was.runs.is_empty() & !runs.is_empty());
    let last = went_on.and_then(|was| was.pace.clone());
    match last.filter(|last| last.cpu_us <= cpu_us) {
        Some(pace) => pace.told(ctx, cpu_us),
        None => Pace::from(ctx.env().height, ctx.env().time, cpu_us),
    }
}

/// All the CPU time there was while runs went on. A count lower than the last is of a halo that began again
/// from nothing, and what other programs used while none went on isn't the next run's.
fn grown(was: Option<&Use>, cpu_us: Option<u64>) -> Option<u64> {
    let so_far = was.and_then(|was| was.cpu_us);
    let Some(now) = cpu_us else {
        return so_far;
    };
    let went_on = was.filter(|was| !was.runs.is_empty());
    let more = (went_on.and_then(|was| was.pace.as_ref()))
        .map_or(0, |pace| now.checked_sub(pace.cpu_us).unwrap_or(now));
    Some(so_far.unwrap_or(0).saturating_add(more))
}

/// An earlier build took a word that landed late for one of a halo that began again, and added all its halo
/// had counted once more each time. How often it did isn't known, so what each computer took adds up from
/// here on.
pub(crate) fn adds_up_anew(
    ctx: &ExecCtx,
    after: Option<&[u8]>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let kept = USES.batch(ctx, after, limit)?;
    for (node, used) in kept.rows {
        let cpu_us = used.cpu_us.map(|_| 0);
        USES.put(ctx, &node, &Use { cpu_us, ..used });
    }
    Ok(kept.next)
}

/// What its computer saw of each run that has ended there, told once the run itself had closed. The
/// halo goes on naming it for a while, and only its first word counts.
fn last_seen(
    ctx: &ExecCtx,
    node: &Vec<u8>,
    told: &[RunInUse],
    was: Option<&Use>,
    runs: &[Going],
) -> Result<(), Error> {
    let mut rows = ENDED_RUNS.get(ctx, node)?.unwrap_or_default();
    let mut moved = false;
    for row in &mut rows {
        let Some(mut ended) = row.read() else {
            continue;
        };
        let run = (told.iter()).find(|run| (run.id, run.assigned) == (ended.id, ended.assigned));
        let known = was.and_then(|was| was.run(ended.id, ended.assigned));
        let Some(run) = run.filter(|_| known.is_some() | ended.cpu_us.is_none()) else {
            continue;
        };
        let going = match known {
            Some(known) => known.clone(),
            None => Going::begun(run.id, run.assigned),
        };
        let going = going.told(ctx, run, runs.len() as u64)?;
        going.left(&mut ended);
        ended.memory_most = run.memory_most;
        ended.ran_out_of_memory = run.ran_out_of_memory;
        *row = Open::of(&ended);
        moved = true;
    }
    if moved {
        ENDED_RUNS.put(ctx, node, &rows);
    }
    Ok(())
}

/// Remembers how a run ended on the computer it was handed to, with what the computer had said of it by
/// then. Its last word on the run comes after (`last_seen`).
pub(crate) fn ended(ctx: &ExecCtx, id: u64, asked: &Asking, outcome: Outcome) -> Result<(), Error> {
    let Some((node, assigned)) = &asked.on else {
        return Ok(());
    };
    let run = &asked.run;
    let handed = HANDED_AT.get(ctx, &id)?;
    let mut ended = EndedRun {
        id,
        account: run.account,
        label: label_of(&run.body),
        toolchain: toolchain_of(&run.body),
        keep: run.keep.clone(),
        outcome,
        ran_out_of_memory: false,
        assigned: *assigned,
        ended: ctx.env().height,
        took_ms: handed.map(|handed| ctx.env().time.saturating_sub(handed)),
        cpu_us: None,
        memory: None,
        memory_most: None,
        others: None,
        share: halo_queue::share_of(ctx, node)?,
    };
    let known = USES.get(ctx, node)?;
    if let Some(going) = known.as_ref().and_then(|known| known.run(id, *assigned)) {
        going.left(&mut ended);
    }
    let mut rows = ENDED_RUNS.get(ctx, node)?.unwrap_or_default();
    rows.insert(0, Open::of(&ended));
    rows.truncate(ENDED_KEPT);
    ENDED_RUNS.put(ctx, node, &rows);
    Ok(())
}

pub(crate) fn handed(ctx: &ExecCtx, id: u64) {
    HANDED_AT.put(ctx, &id, &ctx.env().time);
}

pub(crate) fn is_over(ctx: &ExecCtx, id: u64) {
    HANDED_AT.remove(ctx, &id);
}

/// A computer that runs compute no more takes with it all that was said of it.
pub(crate) fn forget(ctx: &ExecCtx, node: &Vec<u8>) {
    USES.remove(ctx, node);
    ENDED_RUNS.remove(ctx, node);
    DISKS.remove(ctx, node);
}

pub(crate) fn uses(
    ctx: &QueryCtx,
    node: Option<Vec<u8>>,
    page: &PageRequest,
) -> Result<PageResponse<Open<ComputerUse>>, Error> {
    let of_the_one = match node {
        None => {
            return Ok(USES
                .range(ctx, page)?
                .map(|(node, used)| answered(node, used)));
        }
        Some(node) => USES.get(ctx, &node)?.map(|used| answered(node, used)),
    };
    Ok(PageResponse {
        height: ctx.env().height,
        items: of_the_one.into_iter().collect(),
        next: None,
    })
}

fn answered(node: Vec<u8>, used: Use) -> Open<ComputerUse> {
    Open::of(&ComputerUse {
        node,
        computer: used.computer,
        at: used.at,
        cpus: used.pace.and_then(|pace| pace.cpus),
        cpu_us: used.cpu_us,
        memory: used.memory,
        files_read: used.files_read,
        disk: used.disk,
        disk_room: used.disk_room,
        runs: used.runs.iter().map(|run| Open::of(&run.uses())).collect(),
    })
}

fn computer_of_compute(ctx: &ExecCtx) -> Result<Vec<u8>, Error> {
    let node = ctx.env().signer()?;
    if halo_queue::placed_on(ctx, &node)?.is_none() {
        return Err(unauthorized(format!(
            "node {} runs no compute: only a computer that does says what is in use of it",
            abi::hex(&node)
        )));
    }
    Ok(node)
}

pub(crate) fn said_disk_free(ctx: &ExecCtx, free: u64) -> Result<(), Error> {
    disk_free(ctx, &computer_of_compute(ctx)?, free);
    Ok(())
}

fn disk_free(ctx: &ExecCtx, node: &Vec<u8>, free: u64) {
    let disk = Disk {
        node: node.clone(),
        free,
        at: ctx.env().height,
    };
    DISKS.put(ctx, node, &disk);
}
