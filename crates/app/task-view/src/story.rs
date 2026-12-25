//! What the task itself puts in its flow: each NOW it had as the words of whoever set it, each review by
//! someone other than its owner in a line, and at the very end the words it was asked for in. The
//! rest of its steps are its record's to show.
use ::task_contract::{Happened, Step, TaskRow, What};
use conversations_contract::frame::{Piece, Row, Rows, RowsAsk};
use conversations_contract::{MsgRow, Principal};
use view::prelude::*;
use view::renamed::Names;

use crate::read::{read_asked, read_task, steps_down};
use crate::rows::reviewed;
use crate::words::change_named;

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
    let by = |key: &str, piece: Piece, link: Option<&str>| Row {
        key: format!("{key}-{}", step.seq),
        time: step.at.time,
        actors: vec![step.at.by],
        pieces: vec![piece],
        link: link.map(str::to_owned),
        details: Vec::new(),
    };
    if let What::Now(now) = &step.what {
        let says_something = !now.trim().is_empty();
        return says_something.then(|| by("now", Piece::Said(now.clone()), None));
    }
    let (link, verdict) = review(step, owner)?;
    let (did, _) = reviewed(verdict);
    let change = change_named(link).unwrap_or_else(|| "a code change".to_owned());
    let said = Piece::Text(format!("{did} {change}"));
    Some(by("review", said, Some(link)))
}

fn asked_in((link, message): (String, MsgRow)) -> Option<Row> {
    let Principal::Account(author) = message.author else {
        return None;
    };
    Some(Row {
        key: ASKED.to_owned(),
        time: message.time,
        actors: vec![author],
        pieces: vec![Piece::Said(message.text)],
        link: Some(link),
        details: Vec::new(),
    })
}

fn opened(task: &TaskRow) -> Row {
    Row {
        key: ASKED.to_owned(),
        time: task.created.time,
        actors: vec![task.created.by],
        pieces: vec![Piece::Text("opened this task".to_owned())],
        link: None,
        details: Vec::new(),
    }
}

pub(crate) async fn read(
    host: Host,
    task: u32,
    wanted: RowsAsk,
    asked_in_before: Option<Row>,
) -> Result<Page, Error> {
    let mut names = Names::default();
    let wanted = RowsAsk {
        limit: wanted.limit.max(STEPS_IN_A_PAGE),
        ..wanted
    };
    let (steps, next) = steps_down(&host, &mut names, task, wanted).await?;
    let task = read_task(&host, task).await?;
    let owner = task.as_ref().and_then(|task| task.owner);
    let ends_here = next.is_none();
    let asked_in = match (&task, asked_in_before) {
        (Some(task), None) if ends_here => {
            read_asked(&host, &mut names, task).await.and_then(asked_in)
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
    Ok(Page {
        rows: Rows {
            items: rows.chain(began).collect(),
            next,
            reached: oldest.map(|step| u64::from(step.seq)),
            time: time.into_iter().flatten().min(),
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
    fn a_now_is_its_setters_words_and_a_review_by_someone_else_is_a_line() {
        let now = row(
            &step(4, 21, What::Now("화면을 만들고 있습니다.".into())),
            Some(21),
        );
        let now = now.expect("a NOW is a row");
        assert_eq!(
            (now.key.as_str(), now.actors.as_slice()),
            ("now-4", &[21][..])
        );
        assert_eq!(now.pieces, [Piece::Said("화면을 만들고 있습니다.".into())]);

        let review = row(&step(5, 56, reviewing("approve")), Some(21));
        let review = review.expect("a review is a row");
        assert_eq!(
            review.pieces,
            [Piece::Text("approved programs #2783".into())]
        );
        assert_eq!(review.link.as_deref(), Some(CHANGE));
    }

    #[test]
    fn an_owners_own_review_an_empty_now_and_every_other_step_are_left_to_the_record() {
        let left = [
            reviewing("comment"),
            What::Now("  ".into()),
            What::Owner(Some(21)),
            What::Title("Tasks".into()),
        ];
        for what in left {
            assert_eq!(row(&step(6, 21, what.clone()), Some(21)), None, "{what:?}");
        }
    }
}
