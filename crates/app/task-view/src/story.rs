//! What the task itself puts in its flow: each review by someone other than its owner in a line, and at the
//! very end the message it was asked for in; and which messages there wait for whose answer. The rest of its
//! steps are its record's to show, and its NOW, which is no message, stands at its head (`detail.rs`).
use ::task_contract::{Happened, Step, TaskRow, What};
use conversation::frame::{Piece, Row, Rows, RowsAsk};
use messaging_trait::{Message, Principal, plain_text};
use view::prelude::*;
use view::renamed::Names;

use crate::read::{read_asked, read_task, steps_down};
use crate::rows::reviewed;
use crate::words::{change_named, message_of_the_task};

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

fn review(step: &Step, owner: Option<u64>) -> Option<(&str, &str)> {
    let What::Happened {
        link: Some(link),
        happened: Happened::Review { verdict, .. } | Happened::Reviewed { verdict },
    } = &step.what
    else {
        return None;
    };
    (owner != Some(step.at.by)).then_some((link, verdict))
}

fn row(step: &Step, owner: Option<u64>) -> Option<Row> {
    let (link, verdict) = review(step, owner)?;
    let change = change_named(link);
    let change = change.unwrap_or_else(|| say!(a_code_change).to_owned());
    Some(Row {
        key: format!("review-{}", step.seq),
        time: step.at.time,
        actors: vec![step.at.by],
        pieces: vec![Piece::Text(reviewed(verdict, &change))],
        link: Some(link.to_owned()),
        ..Row::default()
    })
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
    let rows = steps.iter().filter_map(|step| row(step, owner));
    let waits = steps
        .iter()
        .filter_map(|step| said_to(step, chain.as_deref()?));
    Ok(Page {
        rows: Rows {
            items: rows.chain(began).collect(),
            next,
            reached: oldest.map(|step| u64::from(step.seq)),
            time: time.into_iter().flatten().min(),
            said_to: waits.collect(),
        },
        asked_in,
        reviewers: (steps.iter())
            .filter(|step| review(step, owner).is_some())
            .map(|step| step.at.by)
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
    fn a_review_by_someone_else_is_a_line() {
        let review = row(&step(5, 56, reviewing("approve")), Some(21));
        let review = review.expect("a review is a row");
        assert_eq!(
            (review.key.as_str(), &review.actors[..]),
            ("review-5", &[56][..])
        );
        let approved = Piece::Text("approved programs #2783".into());
        assert_eq!(review.pieces, [approved]);
        assert_eq!(review.link.as_deref(), Some(CHANGE));
    }

    #[test]
    fn a_now_an_owners_own_review_and_every_other_step_are_no_rows() {
        let left = [
            What::Now("화면을 만들고 있습니다.".into()),
            reviewing("comment"),
            What::Owner(Some(21)),
            What::Title("Tasks".into()),
        ];
        for what in left {
            let row = row(&step(6, 21, what.clone()), Some(21));
            assert_eq!(row, None, "{what:?}");
        }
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
