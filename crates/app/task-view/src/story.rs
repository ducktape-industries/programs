//! The task supplies the message it was opened from. As the conversation pages back through the
//! steps, gather the reviewers and where each reviewed.
use ::task_contract::{Happened, Step, TaskRow, What};
use conversation::frame::{Piece, Row, Rows, RowsAsk};
use messaging_trait::{Message, Principal, plain_text};
use view::prelude::*;
use view::renamed::Names;

use crate::read::{read_asked, read_task, steps_down};

const STEPS_IN_A_PAGE: u64 = 100;
const ASKED: &str = "asked";

/// The steps one ask reached down to, and who reviewed among them. Where it reached the first,
/// `opened` says who opened the task.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Page {
    next: Option<Vec<u8>>,
    oldest: Option<(u32, u64)>,
    opened: Option<Row>,
    pub(crate) reviewers: Vec<(u64, String)>,
}

impl Page {
    pub(crate) fn reaches_the_first(&self) -> bool {
        self.opened.is_some()
    }

    /// What the ask is answered with: the flow begins with the message the task was asked for in, or
    /// with who opened it where none can be read.
    pub(crate) fn rows(self, asked_in: Option<Row>) -> Rows {
        let began = self.opened.map(|opened| asked_in.unwrap_or(opened));
        let time = [
            self.oldest.map(|(_, time)| time),
            began.as_ref().map(|row| row.time),
        ];
        Rows {
            items: began.into_iter().collect(),
            next: self.next,
            reached: self.oldest.map(|(seq, _)| u64::from(seq)),
            time: time.into_iter().flatten().min(),
            ..Rows::default()
        }
    }
}

fn reviewer(step: &Step, owner: Option<u64>) -> Option<(u64, String)> {
    let What::Happened {
        link: Some(link),
        happened: Happened::Review { .. } | Happened::Reviewed { .. },
    } = &step.what
    else {
        return None;
    };
    (owner != Some(step.at.by)).then(|| (step.at.by, link.clone()))
}

pub(crate) async fn asked_in(host: Host, chain: String, task: u32) -> Result<Option<Row>, Error> {
    let asked = read_asked(&host, &chain, task).await?;
    Ok(asked.and_then(said_in))
}

fn said_in((link, message): (String, Message)) -> Option<Row> {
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

pub(crate) async fn read(host: Host, task: u32, wanted: RowsAsk) -> Result<Page, Error> {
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
    Ok(Page {
        opened: task.filter(|_| next.is_none()).as_ref().map(opened),
        oldest: steps.last().map(|step| (step.seq, step.at.time)),
        reviewers: (steps.iter())
            .filter_map(|step| reviewer(step, owner))
            .collect(),
        next,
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
        assert_eq!(
            reviewed_by(56, reviewing("approve")),
            Some((56, CHANGE.into()))
        );
        assert_eq!(reviewed_by(21, reviewing("comment")), None);
        assert_eq!(reviewed_by(56, What::Title("Tasks".into())), None);
    }
}
