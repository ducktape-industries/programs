//! What a new network wakes its team for from its first day, each under the question it answers (triggers'
//! guide, `## What to ask`). The network may be one laptop that sleeps at night, with one AI account and a
//! small disk, so a limit is here only where being over it is wrong on any network, asleep or awake, and
//! where whoever is woken can do something about it.
//!
//! So some questions stand empty until that network answers them itself. A computer that is asleep says
//! nothing and follows the blocks anew each morning, so neither is a fault here. A network that stands still
//! wakes nobody, so another has to ask whether it lives. What a program uses up, and which other networks
//! are reached, is each network's own. Crash reports of the app go to whoever makes it, and what room a
//! device has never leaves it. Nor is work watched that was begun and doesn't end: a task and a request wait
//! for a person as long as that person likes, and nothing counted says which of them is stuck.
use metrics_contract::{Counted, own_figure};
use program::ProgramId;
use triggers_contract::{Asks, Is, Layer, MILLION, Part, Question, Span, Terms, Than};

use crate::{Reader, runs, runs_as};

const MILLISECOND: u64 = 1_000;
const SECOND: u64 = 1_000 * MILLISECOND;
const MINUTE: u64 = 60 * SECOND;
const GIGABYTE: u64 = 1_000_000_000;

fn over(number: u64) -> Is {
    Is::Over(Than::Number(number))
}

fn under(number: u64) -> Is {
    Is::Under(Than::Number(number))
}

/// So many percent of what another figure says of the same thing.
fn percent_of(figure: impl Into<String>, percent: u64) -> Than {
    Than::ShareOf {
        figure: figure.into(),
        millionths: percent * MILLION / 100,
    }
}

fn now(figure: impl Into<String>, is: Is) -> Part {
    Part {
        figure: figure.into(),
        span: Span::Reading,
        is,
    }
}

fn over_an_hour(figure: impl Into<String>, is: Is) -> Part {
    Part {
        span: Span::Hour,
        ..now(figure, is)
    }
}

/// One trigger of the first day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Watch {
    pub question: Question,
    pub terms: Terms,
}

fn watch(
    (layer, asks): (Layer, Asks),
    (words, why): (&str, &str),
    when: Vec<Part>,
    readings: u32,
) -> Watch {
    let terms = Terms {
        words: words.to_owned(),
        why: why.to_owned(),
        when,
        things: Vec::new(),
        except: Vec::new(),
        readings,
        wake: Vec::new(),
    };
    let question = Question { layer, asks };
    Watch { question, terms }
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
fn slow(pace: u64) -> Vec<Watch> {
    let block = pace * MILLISECOND;
    let half = MINUTE / block / 2;
    let blocks = (half > 0).then(|| {
        watch(
            (Layer::Network, Asks::InTime),
            (say!(slow_blocks), say!(slow_blocks_why)),
            vec![now(Counted::BlockPace.name(), under(half))],
            2,
        )
    });
    let mut slow: Vec<Watch> = blocks.into_iter().collect();
    slow.extend([
        watch(
            (Layer::Network, Asks::Room),
            (say!(full_blocks), say!(full_blocks_why)),
            vec![now(Counted::BlockWork.name(), over(block / 5 * 4))],
            3,
        ),
        watch(
            (Layer::Program, Asks::InTime),
            (say!(slow_op), say!(slow_op_why)),
            vec![now(Counted::OpTime.name(), over(block / 2))],
            2,
        ),
        watch(
            (Layer::Node, Asks::InTime),
            (say!(late_writes), say!(late_writes_why)),
            vec![now(Counted::WriteTime.name(), over(5 * block))],
            2,
        ),
    ]);
    slow
}

impl Watched {
    /// Each trigger in the language of whoever sets the team up, with nobody to wake yet.
    /// A figure that is not read has none of its own: a trigger that stands on it is not judged then, and the
    /// two would wake somebody twice for one thing.
    pub(crate) fn each(&self) -> Vec<Watch> {
        let refused = || Counted::OpsRefused.name();
        let most_of_them = Is::Over(percent_of(Counted::Ops.name(), 50));
        let half_of_what_is_used = Is::Under(percent_of(Counted::MemoryUsed.name(), 50));
        let mut each = vec![watch(
            (Layer::Program, Asks::Alive),
            (say!(unanswered), say!(unanswered_why)),
            vec![now(own_figure(&self.harness, "unanswered"), over(0))],
            3,
        )];
        each.extend(self.pace.into_iter().flat_map(slow));
        each.extend([
            watch(
                (Layer::Program, Asks::Fails),
                (say!(refused_ops), say!(refused_ops_why)),
                vec![
                    over_an_hour(refused(), over(30)),
                    over_an_hour(refused(), most_of_them),
                ],
                2,
            ),
            watch(
                (Layer::App, Asks::InTime),
                (say!(slow_answers), say!(slow_answers_why)),
                vec![now(Counted::QueryTime.name(), over(SECOND))],
                3,
            ),
            watch(
                (Layer::App, Asks::Fails),
                (say!(cut_off_answers), say!(cut_off_answers_why)),
                vec![over_an_hour(Counted::QueriesCut.name(), over(10))],
                1,
            ),
            watch(
                (Layer::Node, Asks::Room),
                (say!(full_disk), say!(full_disk_why)),
                vec![now(Counted::DiskFree.name(), under(10 * GIGABYTE))],
                3,
            ),
            watch(
                (Layer::Node, Asks::Room),
                (say!(little_memory), say!(little_memory_why)),
                vec![now(Counted::MemoryLeft.name(), half_of_what_is_used)],
                3,
            ),
            watch(
                (Layer::Program, Asks::Alive),
                (say!(unjudged_trigger), say!(unjudged_trigger_why)),
                vec![now(
                    own_figure(&self.triggers, "unjudged-for"),
                    over(30 * MINUTE),
                )],
                2,
            ),
        ]);
        each
    }
}
