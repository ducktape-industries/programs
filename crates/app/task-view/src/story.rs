//! What the task itself puts in its flow: at the very end, the message it was asked for in; which messages there wait for
//! whose answer; and whose work is told there, its owner's. Its steps, the reviews among them, are its record's to show (`rows.rs`), and its NOW, which is
//! no message, stands at its head (`detail.rs`).
use ::task_contract::{Happened, Step, TaskRow, What};
use conversation::frame::{Piece, Row, Rows, RowsAsk};
use messaging_trait::{Message, Principal, plain_text};
use view::prelude::*;
use view::renamed::Names;

use crate::read::{read_asked, read_task, steps_down};
use crate::words::message_of_the_task;

const STEPS_IN_A_PAGE: u64 = 100;
const ASKED: &str = "asked";

/// The rows one ask is answered with, and what the view keeps of them: the message the task was asked
/// for in, once it was read, and who reviewed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Page {
    pub(crate) rows: Rows,
    pub(crate) asked_in: Option<Row>,
    pub(crate) reviewers: Vec<u64>,
}

fn reviewer(step: &Step, owner: Option<u64>) -> Option<u64> {
    let What::Happened {
        link: Some(_),
        happened: Happened::Review { .. } | Happened::Reviewed { .. },
    } = &step.what
    else {
        return None;
    };
    Some(step.at.by).filter(|by| owner != Some(*by))
}

fn asked_in((link, message): (String, Message)) -> Option<Row> {
    let Principal::Account(author) = message.author else {
        return None;
    };
    Some(Row {
        key: ASKED.to_owned(),
        time: message.time,
        actors: vec![author],
        pieces: vec![Piece::Said(plain_text(&message.blocks))],
        link: Some(link),
        blocks: message.blocks,
        ..Row::default()
    })
}

fn opened(task: &TaskRow) -> Row {
    Row {
        key: ASKED.to_owned(),
        time: task.created.time,
        actors: vec![task.created.by],
        pieces: vec![Piece::Text(say!(opened_this_task).to_owned())],
        ..Row::default()
    }
}

fn said_to(step: &Step, chain: &str) -> Option<(u64, u64)> {
    let What::Awaits {
        link,
        awaited: Some(awaited),
    } = &step.what
    else {
        return None;
    };
    let message = message_of_the_task(link, chain, step.task)?;
    Some((message, *awaited))
}

pub(crate) async fn read(
    host: Host,
    chain: Option<String>,
    task: u32,
    wanted: RowsAsk,
    asked_in_before: Option<Row>,
) -> Result<Page, Error> {
    let mut names = Names::default();
    let wanted = RowsAsk {
        limit: wanted.limit.max(STEPS_IN_A_PAGE),
        ..wanted
    };
    let ((steps, next), task) = futures::future::try_join(
        steps_down(&host, &mut names, task, wanted),
        read_task(&host, task),
    )
    .await?;
    let owner = task.as_ref().and_then(|task| task.owner);
    let ends_here = next.is_none();
    let asked_in = match (&task, asked_in_before) {
        (Some(task), None) if ends_here => {
            let chain = chain.as_deref().unwrap_or_default();
            read_asked(&host, chain, task).await.and_then(asked_in)
        }
        (_, before) => before,
    };
    let began = task.filter(|_| ends_here);
    let began = began.map(|task| asked_in.clone().unwrap_or_else(|| opened(&task)));
    let oldest = steps.last();
    let time = [
        oldest.map(|step| step.at.time),
        began.as_ref().map(|row| row.time),
    ];
    let waits = steps
        .iter()
        .filter_map(|step| said_to(step, chain.as_deref()?));
    Ok(Page {
        rows: Rows {
            items: began.into_iter().collect(),
            next,
            reached: oldest.map(|step| u64::from(step.seq)),
            time: time.into_iter().flatten().min(),
            said_to: waits.collect(),
            told_by: owner,
        },
        asked_in,
        reviewers: (steps.iter())
            .filter_map(|step| reviewer(step, owner))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use ::task::Stamp;

    use super::*;

    const CHANGE: &str = "duck://duckpond-725bcad1/@ducktape-industries/forge/programs/change/2783";

    fn step(seq: u32, by: u64, what: What) -> Step {
        Step {
            task: 2060,
            seq,
            at: Stamp {
                by,
                height: u64::from(seq),
                time: u64::from(seq) * 1_000,
            },
            what,
        }
    }

    fn reviewing(verdict: &str) -> What {
        What::Happened {
            link: Some(CHANGE.into()),
            happened: Happened::Review {
                id: 1,
                verdict: verdict.into(),
            },
        }
    }

    #[test]
    fn who_reviewed_is_known_by_the_review_alone_and_never_the_owner() {
        let reviewed_by = |by: u64, what: What| reviewer(&step(5, by, what), Some(21));
        assert_eq!(reviewed_by(56, reviewing("approve")), Some(56));
        assert_eq!(reviewed_by(21, reviewing("comment")), None);
        assert_eq!(reviewed_by(56, What::Title("Tasks".into())), None);
    }

    #[test]
    fn a_message_of_the_tasks_talk_that_waits_for_someone_is_said_to_them() {
        const HERE: &str = "duck://duckpond-725bcad1/@ducktape-industries";
        let waits_at = |place: &str, awaited: Option<u64>| {
            let link = format!("{HERE}/{place}");
            let awaits = step(7, 21, What::Awaits { link, awaited });
            said_to(&awaits, "duckpond-725bcad1")
        };
        assert_eq!(waits_at("task/2060/41", Some(18)), Some((41, 18)));
        let by_its_conversation = "conversations/%40ducktape-industries/task/task/2060/41";
        assert_eq!(waits_at(by_its_conversation, Some(18)), Some((41, 18)));
        for (place, awaited) in [
            ("task/2060/41", None),
            ("task/2060", Some(18)),
            ("task/2061/41", Some(18)),
            ("forge/programs/change/2783", Some(56)),
        ] {
            assert_eq!(waits_at(place, awaited), None, "{place}");
        }
    }
}
