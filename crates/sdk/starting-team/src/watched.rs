//! What a new network wakes its team for from its first day. The network may be one laptop that sleeps at
//! night, with one AI account and a small disk, so a limit is here only where being over it is wrong on any
//! network, asleep or awake, and where whoever is woken can do something about it.
use metrics_contract::{Counted, own_figure};
use program::ProgramId;
use triggers_contract::{Is, Part, Span, Terms, Than};

use crate::{Reader, runs, runs_as};

const MILLISECOND: u64 = 1_000;
const MINUTE: u64 = 60_000 * MILLISECOND;
const GIGABYTE: u64 = 1_000_000_000;

fn over(number: u64) -> Is {
    Is::Over(Than::Number(number))
}

fn under(number: u64) -> Is {
    Is::Under(Than::Number(number))
}

/// Under half of what another figure says of the same thing, which fits any size of computer.
fn under_half_of(figure: Counted) -> Is {
    Is::Under(Than::ShareOf {
        figure: figure.name().to_owned(),
        millionths: 500_000,
    })
}

fn terms((words, why): (&str, &str), figure: String, is: Is, readings: u32) -> Terms {
    let span = Span::Reading;
    Terms {
        words: words.to_owned(),
        why: why.to_owned(),
        when: vec![Part { figure, span, is }],
        things: Vec::new(),
        except: Vec::new(),
        readings,
        wake: Vec::new(),
    }
}

/// What the limits are made of that one network has otherwise than another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Watched {
    pub harness: ProgramId,
    pub triggers: ProgramId,
    /// The milliseconds from one block to the next, where valset keeps them. A network founded before it
    /// did, on which no vote has set them since, has none here, and nothing that is slow only beside
    /// the pace is watched there.
    pub pace: Option<u64>,
}

pub(crate) async fn on<R: Reader>(reader: &R) -> Result<Option<Watched>, R::Refused> {
    if !runs(reader, metrics_contract::PROGRAM).await? {
        return Ok(None);
    }
    let harness = runs_as(reader, harness_contract::PROGRAM).await?;
    let triggers = runs_as(reader, triggers_contract::PROGRAM).await?;
    let (Some(harness), Some(triggers)) = (harness, triggers) else {
        return Ok(None);
    };
    let (now, next) = reader.asked(valset_contract::ask::BlockTime).await?;
    Ok(Some(Watched {
        harness,
        triggers,
        pace: next.map(|next| next.millis).or(now),
    }))
}

/// What is slow beside the time from one block to the next. Blocks are counted whole, so where less than two
/// are due a minute, half as many can't be told.
fn slow(pace: u64) -> Vec<Terms> {
    let counted = |figure: Counted| figure.name().to_owned();
    let block = pace * MILLISECOND;
    let half = MINUTE / block / 2;
    let blocks = (half > 0).then(|| {
        terms(
            (say!(slow_blocks), say!(slow_blocks_why)),
            counted(Counted::BlockPace),
            under(half),
            2,
        )
    });
    let mut slow: Vec<Terms> = blocks.into_iter().collect();
    slow.extend([
        terms(
            (say!(slow_op), say!(slow_op_why)),
            counted(Counted::OpTime),
            over(block / 2),
            2,
        ),
        terms(
            (say!(late_writes), say!(late_writes_why)),
            counted(Counted::WriteTime),
            over(5 * block),
            2,
        ),
    ]);
    slow
}

impl Watched {
    /// The terms of each trigger, in the language of whoever sets the team up, with nobody to wake yet.
    /// A figure that is not read has none of its own: a trigger that stands on it is not judged then, and the
    /// two would wake somebody twice for one thing.
    pub(crate) fn terms(&self) -> Vec<Terms> {
        let mut each = vec![terms(
            (say!(unanswered), say!(unanswered_why)),
            own_figure(&self.harness, "unanswered"),
            over(0),
            3,
        )];
        each.extend(self.pace.into_iter().flat_map(slow));
        each.extend([
            terms(
                (say!(full_disk), say!(full_disk_why)),
                Counted::DiskFree.name().to_owned(),
                under(10 * GIGABYTE),
                3,
            ),
            terms(
                (say!(little_memory), say!(little_memory_why)),
                Counted::MemoryLeft.name().to_owned(),
                under_half_of(Counted::MemoryUsed),
                3,
            ),
            terms(
                (say!(unjudged_trigger), say!(unjudged_trigger_why)),
                own_figure(&self.triggers, "unjudged-for"),
                over(30 * MINUTE),
                2,
            ),
        ]);
        each
    }
}
