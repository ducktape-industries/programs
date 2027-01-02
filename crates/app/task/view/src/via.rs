//! Who had steps of a task made in somebody's name: an agent that a person entrusted with ops of
//! task's makes a step as that person, and identity keeps who it was (`DoneBy`), by the block the op
//! ran in. What happened at a link is told there, by the program that keeps it.
use std::collections::{BTreeSet, HashMap};

use ::task_contract::{PROGRAM, Step, What};
use identity_role::{DoneFor, Ran, SentAt, ask};
use view::prelude::*;

/// The account that had a step made, by the step's number: only of steps that name another account.
pub(crate) type Via = HashMap<u32, u64>;

fn ops_that_make(what: &What) -> &'static [&'static str] {
    match what {
        What::Opened(_) => &["open", "open_under", "open_sized"],
        What::Now(_) => &["set_now", "open", "open_under", "open_sized"],
        What::Status(_) => &["set_status"],
        What::Owner(_) => &["assign", "open", "open_under", "open_sized"],
        What::Title(_) => &["retitle"],
        What::Linked(_) => &[
            "link",
            "await",
            "await_also",
            "await_instead",
            "recommend",
            "open",
            "open_under",
            "open_sized",
        ],
        What::Unlinked(_) => &["unlink"],
        What::Note(_) => &["note", "answer"],
        What::Brief(_) => &[
            "set_brief",
            "write_brief",
            "open",
            "open_under",
            "open_sized",
        ],
        What::Kind { .. } => &["set_link_kind"],
        What::Awaits { .. } => &["await", "await_also", "await_instead", "recommend"],
        What::Unawaited(_) => &["set_status", "unlink", "await", "answer"],
        What::Happened { .. } => &[],
    }
}

fn made_by(step: &Step, sent: &[DoneFor]) -> Option<u64> {
    let at = (step.at.by, step.at.height);
    let ops = ops_that_make(&step.what);
    let of_the_step = |sent: &&DoneFor| {
        let is_there = (sent.account, sent.height) == at;
        is_there && ops.contains(&sent.op.op.as_str())
    };
    sent.iter().find(of_the_step).map(|sent| sent.by)
}

pub(crate) async fn read(host: &Host, steps: &[Step]) -> Via {
    let of_task = steps
        .iter()
        .filter(|step| !ops_that_make(&step.what).is_empty());
    let places: BTreeSet<(u64, u64)> = of_task.map(|step| (step.at.by, step.at.height)).collect();
    if places.is_empty() {
        return Via::default();
    }
    let ops = places.into_iter().map(|(account, height)| {
        Ran::At(SentAt {
            account,
            program: PROGRAM.to_owned(),
            height,
        })
    });
    let asked = ask::DoneBy { ops: ops.collect() };
    let sent = host.query(asked).await.unwrap_or_default();
    let sent: Vec<DoneFor> = sent.iter().filter_map(|sent| sent.read()).collect();
    let named = |step: &Step| Some((step.seq, made_by(step, &sent)?));
    steps.iter().filter_map(named).collect()
}

#[cfg(test)]
mod tests {
    use ::task::Stamp;
    use identity_role::NamedOp;

    use super::*;

    const PERSON: u64 = 15;
    const AGENT: u64 = 21;

    fn step(what: What) -> Step {
        Step {
            task: 7,
            seq: 1,
            at: Stamp {
                by: PERSON,
                height: 40,
                time: 40_000,
            },
            what,
        }
    }

    fn sent(op: &str, height: u64) -> DoneFor {
        DoneFor {
            account: PERSON,
            by: AGENT,
            op: NamedOp {
                program: PROGRAM.into(),
                op: op.into(),
            },
            time: 40_000,
            height,
        }
    }

    #[test]
    fn a_step_names_who_had_it_made_and_no_other_step_of_that_block_does() {
        let titled = step(What::Title("Doors".into()));
        assert_eq!(made_by(&titled, &[sent("retitle", 40)]), Some(AGENT));
        for another in [sent("set_now", 40), sent("retitle", 41)] {
            assert_eq!(made_by(&titled, &[another]), None);
        }
    }
}
