//! The task's steps as rows of its conversation (`conversations::frame::Row`), newest first: a row a
//! step, checks on one commit of a linked change and a run of posts in one linked place each folded
//! into one over every page read so far, and the task's own messages left to its conversation.
use std::collections::BTreeSet;

use ::task::{Happened, Status, Step, What};
use conversations::frame::{Piece, Row, Rows, Tone};

use crate::read::status_word;
use crate::told::{Told, lines};

pub fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

fn status_tone(status: Status) -> Tone {
    match status {
        Status::Active => Tone::Good,
        Status::Waiting => Tone::Warning,
        Status::Done => Tone::Good,
        Status::Todo | Status::Cancelled => Tone::Quiet,
    }
}

fn check_tone(state: &str) -> Tone {
    match state {
        "passed" | "success" => Tone::Good,
        "failed" | "failure" | "errored" | "error" => Tone::Danger,
        "pending" | "running" | "queued" => Tone::Warning,
        _ => Tone::Quiet,
    }
}

fn verdict_tone(verdict: &str) -> Tone {
    let verdict = verdict.to_ascii_lowercase();
    match verdict.as_str() {
        "approve" | "approved" => Tone::Good,
        "request_changes" | "requestchanges" | "request changes" => Tone::Danger,
        _ => Tone::Plain,
    }
}

fn place(link: &str, label: &dyn Fn(&str) -> String) -> Piece {
    Piece::Link {
        text: label(link),
        href: link.to_owned(),
    }
}

fn happened(link: Option<&str>, happened: &Happened, label: &dyn Fn(&str) -> String) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = link.map(|link| place(link, label)).into_iter().collect();
    pieces.extend(match happened {
        Happened::Opened { head } => vec![Piece::Text(format!("opened at {}", short(head)))],
        Happened::Pushed { head } => vec![Piece::Text(format!("pushed {}", short(head)))],
        Happened::Reviewed { verdict } | Happened::Review { verdict, .. } => vec![
            Piece::Text("reviewed".into()),
            Piece::State {
                text: verdict.clone(),
                tone: verdict_tone(verdict),
            },
        ],
        Happened::Merged { commit } => vec![
            Piece::State {
                text: "merged".into(),
                tone: Tone::Good,
            },
            Piece::Text(format!("as {}", short(commit))),
        ],
        Happened::Closed => vec![Piece::State {
            text: "closed".into(),
            tone: Tone::Quiet,
        }],
        Happened::Checked { context, state, .. } => vec![
            Piece::Text(context.clone()),
            Piece::State {
                text: state.clone(),
                tone: check_tone(state),
            },
        ],
        Happened::Said { .. } => vec![Piece::Text("wrote".into())],
    });
    pieces
}

fn own(what: &What, label: &dyn Fn(&str) -> String) -> Vec<Piece> {
    match what {
        What::Opened(title) => vec![
            Piece::Text("opened the task".into()),
            Piece::Strong(title.clone()),
        ],
        What::Now(now) => vec![Piece::Text("NOW:".into()), Piece::Strong(now.clone())],
        What::Status(status) => vec![
            Piece::Text("set the status to".into()),
            Piece::State {
                text: status_word((*status).into()).to_owned(),
                tone: status_tone(*status),
            },
        ],
        What::Owner(Some(owner)) => {
            vec![Piece::Text("handed it to".into()), Piece::Account(*owner)]
        }
        What::Owner(None) => vec![Piece::Text("left it without an owner".into())],
        What::Title(title) => vec![
            Piece::Text("renamed it".into()),
            Piece::Strong(title.clone()),
        ],
        What::Linked(link) => vec![Piece::Text("linked".into()), place(link, label)],
        What::Unlinked(link) => vec![Piece::Text("unlinked".into()), place(link, label)],
        What::Note(note) => vec![Piece::Text(note.clone())],
        What::Brief(_) => vec![Piece::Text("changed the brief".into())],
        What::Kind { link, kind } if kind.is_empty() => {
            vec![Piece::Text("unmarked".into()), place(link, label)]
        }
        What::Kind { link, kind } => vec![
            Piece::Text("marked".into()),
            place(link, label),
            Piece::Text("as".into()),
            Piece::State {
                text: kind.clone(),
                tone: Tone::Plain,
            },
        ],
        What::Happened {
            link,
            happened: done,
        } => happened(link.as_deref(), done, label),
    }
}

fn link_of(what: &What) -> Option<String> {
    match what {
        What::Linked(link) | What::Unlinked(link) | What::Kind { link, .. } => Some(link.clone()),
        What::Happened { link, .. } => link.clone(),
        _ => None,
    }
}

fn checks_row(steps: &[&Step], link: &str, commit: &str, label: &dyn Fn(&str) -> String) -> Row {
    let mut latest: Vec<(String, String)> = Vec::new();
    for step in steps.iter().rev() {
        if let What::Happened {
            happened: Happened::Checked { context, state, .. },
            ..
        } = &step.what
        {
            match latest.iter_mut().find(|(named, _)| named == context) {
                Some(known) => known.1 = state.clone(),
                None => latest.push((context.clone(), state.clone())),
            }
        }
    }
    let count = |tone: Tone| {
        let toned = |(_, state): &&(String, String)| check_tone(state) == tone;
        latest.iter().filter(toned).count() as u64
    };
    let (passed, failed) = (count(Tone::Good), count(Tone::Danger));
    let mut pieces = vec![
        place(link, label),
        Piece::Text(format!("{} checks", short(commit))),
        Piece::Count {
            n: passed,
            label: "passed".into(),
            tone: Tone::Good,
        },
    ];
    if failed > 0 {
        pieces.push(Piece::Count {
            n: failed,
            label: "failed".into(),
            tone: Tone::Danger,
        });
    }
    let grid = (latest.iter())
        .map(|(context, state)| (format!("{context}: {state}"), check_tone(state)))
        .collect();
    pieces.push(Piece::Grid(grid));
    let details = (latest.iter())
        .map(|(context, state)| {
            vec![
                Piece::Text(context.clone()),
                Piece::State {
                    text: state.clone(),
                    tone: check_tone(state),
                },
            ]
        })
        .collect();
    let oldest = steps.last().expect("a fold holds a step");
    let newest = steps.first().expect("a fold holds a step");
    Row {
        key: format!("checks-{}", newest.seq),
        time: oldest.at.time,
        actors: Vec::new(),
        pieces,
        link: Some(link.to_owned()),
        details,
    }
}

fn posts_row(steps: &[&Step], link: &str, label: &dyn Fn(&str) -> String) -> Row {
    let mut actors: Vec<u64> = Vec::new();
    for step in steps {
        if !actors.contains(&step.at.by) {
            actors.push(step.at.by);
        }
    }
    let newest = steps.first().expect("a fold holds a step");
    let words = match steps.len() {
        1 => "1 post".to_owned(),
        posts => format!("{posts} posts"),
    };
    Row {
        key: format!("said-{}", newest.seq),
        time: newest.at.time,
        actors,
        pieces: vec![place(link, label), Piece::Text(words)],
        link: Some(link.to_owned()),
        details: Vec::new(),
    }
}

struct Checks<'a> {
    at: usize,
    link: String,
    commit: String,
    steps: Vec<&'a Step>,
}

struct Posts<'a> {
    link: String,
    steps: Vec<&'a Step>,
}

fn said_in(what: &What) -> Option<&str> {
    match what {
        What::Happened {
            link: Some(link),
            happened: Happened::Said { .. },
        } => Some(link),
        _ => None,
    }
}

#[derive(Default)]
pub struct Held {
    task: Option<u32>,
    next: Option<Vec<u8>>,
    steps: Vec<Step>,
}

impl Held {
    pub fn page(
        &mut self,
        task: u32,
        after: Option<Vec<u8>>,
        steps: Vec<Step>,
        next: Option<Vec<u8>>,
        label: &dyn Fn(&str) -> String,
        told: &Told,
    ) -> Rows {
        let seqs: BTreeSet<u32> = steps.iter().map(|step| step.seq).collect();
        let fresh = |seq: u32| seqs.contains(&seq);
        if after.is_none() {
            *self = Held {
                task: Some(task),
                ..Held::default()
            };
        }
        if self.task != Some(task) || after != self.next {
            let items = rows(&steps, &fresh, label, told);
            return Rows { items, next };
        }
        self.steps.extend(steps);
        self.next.clone_from(&next);
        let items = rows(&self.steps, &fresh, label, told);
        Rows { items, next }
    }
}

fn touched(steps: &[&Step], fresh: &dyn Fn(u32) -> bool) -> bool {
    steps.iter().any(|step| fresh(step.seq))
}

fn rows(
    newest_first: &[Step],
    fresh: &dyn Fn(u32) -> bool,
    label: &dyn Fn(&str) -> String,
    told: &Told,
) -> Vec<Row> {
    let mut rows: Vec<(Row, bool)> = Vec::new();
    let mut checks: Vec<Checks> = Vec::new();
    let mut posts: Option<Posts> = None;
    for step in newest_first {
        let here = said_in(&step.what);
        let same_place = posts.as_ref().map(|run| Some(run.link.as_str()) == here);
        let ended = match same_place {
            Some(false) => posts.take(),
            _ => None,
        };
        if let Some(run) = ended {
            let row = posts_row(&run.steps, &run.link, label);
            rows.push((row, touched(&run.steps, fresh)));
        }
        match &step.what {
            What::Happened {
                link: None,
                happened: Happened::Said { .. },
            } => {}
            What::Happened {
                link: Some(link),
                happened: Happened::Said { .. },
            } => match &mut posts {
                Some(run) => run.steps.push(step),
                None => {
                    posts = Some(Posts {
                        link: link.clone(),
                        steps: vec![step],
                    })
                }
            },
            What::Happened {
                link: Some(link),
                happened: Happened::Checked { commit, .. },
            } => {
                let key = (link.as_str(), commit.as_str());
                let known = (checks.iter_mut())
                    .find(|fold| (fold.link.as_str(), fold.commit.as_str()) == key);
                match known {
                    Some(fold) => fold.steps.push(step),
                    None => {
                        checks.push(Checks {
                            at: rows.len(),
                            link: link.clone(),
                            commit: commit.clone(),
                            steps: vec![step],
                        });
                        rows.push((Row::default(), false));
                    }
                }
            }
            what => {
                let (gist, rest) = lines(told.of(what));
                let mut pieces = own(what, label);
                pieces.extend(gist.map(Piece::Text));
                let row = Row {
                    key: format!("step-{}", step.seq),
                    time: step.at.time,
                    actors: vec![step.at.by],
                    pieces,
                    link: link_of(what),
                    details: rest
                        .into_iter()
                        .map(|line| vec![Piece::Text(line)])
                        .collect(),
                };
                rows.push((row, fresh(step.seq)));
            }
        }
    }
    if let Some(run) = posts {
        let row = posts_row(&run.steps, &run.link, label);
        rows.push((row, touched(&run.steps, fresh)));
    }
    for fold in checks {
        let row = checks_row(&fold.steps, &fold.link, &fold.commit, label);
        rows[fold.at] = (row, touched(&fold.steps, fresh));
    }
    rows.into_iter()
        .filter_map(|(row, answered)| answered.then_some(row))
        .collect()
}

#[cfg(test)]
mod tests {
    use ::task::Stamp;

    use super::*;

    const CHANGE: &str = "duck://duckpond-725bcad1/forge/programs/change/1490";
    const SPEC: &str = "duck://duckpond-725bcad1/@ducktape-industries/pages/1796200001";

    fn step(seq: u32, by: u64, what: What) -> Step {
        Step {
            task: 1111,
            seq,
            at: Stamp {
                by,
                height: u64::from(seq),
                time: u64::from(seq),
            },
            what,
        }
    }

    fn checked(commit: &str, context: &str, state: &str) -> What {
        What::Happened {
            link: Some(CHANGE.into()),
            happened: Happened::Checked {
                commit: commit.into(),
                context: context.into(),
                state: state.into(),
            },
        }
    }

    fn said(link: Option<&str>, seq: u64) -> What {
        What::Happened {
            link: link.map(str::to_owned),
            happened: Happened::Said { seq, thread: None },
        }
    }

    fn named(link: &str) -> String {
        match link {
            CHANGE => "programs #1490".into(),
            _ => "spec page".into(),
        }
    }

    fn rows(newest_first: &[Step], named: &dyn Fn(&str) -> String) -> Vec<Row> {
        super::rows(newest_first, &|_| true, named, &Told::default())
    }

    #[test]
    fn a_fold_a_page_edge_cuts_comes_again_whole_under_its_key_as_the_older_page_lands() {
        let mut held = Held::default();
        let newer = vec![
            step(5, 37, checked("aaaaaaa1", "crates", "passed")),
            step(4, 21, What::Note("between".into())),
        ];
        let first = held.page(1111, None, newer, Some(vec![4]), &named, &Told::default());
        let keys: Vec<&str> = first.items.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["checks-5", "step-4"]);
        let older = vec![
            step(3, 37, checked("aaaaaaa1", "schema", "failed")),
            step(2, 37, checked("aaaaaaa1", "crates", "failed")),
            step(1, 21, What::Note("before".into())),
        ];
        let second = held.page(1111, Some(vec![4]), older, None, &named, &Told::default());
        let keys: Vec<&str> = second.items.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["checks-5", "step-1"], "the fold again, whole");
        let fold = &second.items[0];
        assert_eq!(fold.time, 2);
        assert_eq!(fold.details.len(), 2);
        assert!(fold.pieces.contains(&Piece::Count {
            n: 1,
            label: "passed".into(),
            tone: Tone::Good
        }));
        let stray = vec![step(8, 21, What::Note("stray".into()))];
        let stray = held.page(1111, Some(vec![9]), stray, None, &named, &Told::default());
        assert_eq!(stray.items.len(), 1);
        assert_eq!(held.steps.len(), 5, "an ask off the held pages leaves them");
    }

    #[test]
    fn checks_on_one_commit_fold_into_one_row_at_the_first_with_each_contexts_latest() {
        let newest_first = vec![
            step(4, 37, checked("bbbbbbb1", "crates", "passed")),
            step(3, 37, checked("aaaaaaa1", "crates", "passed")),
            step(2, 21, What::Note("between".into())),
            step(1, 37, checked("aaaaaaa1", "schema", "passed")),
            step(0, 37, checked("aaaaaaa1", "crates", "failed")),
        ];
        let rows = rows(&newest_first, &named);
        let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["checks-4", "checks-3", "step-2"]);
        let first = &rows[1];
        assert_eq!(first.time, 0, "placed where the first check ended");
        assert_eq!(first.link.as_deref(), Some(CHANGE));
        assert!(first.pieces.contains(&Piece::Count {
            n: 2,
            label: "passed".into(),
            tone: Tone::Good
        }));
        let failed = first
            .pieces
            .iter()
            .any(|piece| matches!(piece, Piece::Count { label, .. } if label == "failed"));
        assert!(!failed, "a check failed then passed counts as passed");
        assert_eq!(first.details.len(), 2);
    }

    #[test]
    fn the_tasks_own_messages_make_no_row_and_a_run_of_posts_in_one_place_folds() {
        let newest_first = vec![
            step(6, 15, said(None, 9)),
            step(5, 17, said(Some(SPEC), 3)),
            step(4, 15, said(Some(SPEC), 2)),
            step(3, 15, said(Some(SPEC), 1)),
            step(2, 56, said(Some(CHANGE), 1)),
            step(1, 21, What::Status(Status::Active)),
        ];
        let rows = rows(&newest_first, &named);
        let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["said-5", "said-2", "step-1"]);
        assert_eq!(rows[0].actors, [17, 15]);
        assert_eq!(
            rows[0].pieces,
            [
                Piece::Link {
                    text: "spec page".into(),
                    href: SPEC.into()
                },
                Piece::Text("3 posts".into())
            ]
        );
        assert_eq!(rows[2].actors, [21]);
        assert_eq!(
            rows[2].pieces[1],
            Piece::State {
                text: "Active".into(),
                tone: Tone::Good
            }
        );
    }

    #[test]
    fn a_linked_changes_step_says_its_first_line_of_what_forge_keeps_and_folds_the_rest() {
        let opened = What::Happened {
            link: Some(CHANGE.into()),
            happened: Happened::Opened {
                head: "aaaaaaa1".into(),
            },
        };
        let pushed = What::Happened {
            link: Some(CHANGE.into()),
            happened: Happened::Pushed {
                head: "bbbbbbb2".into(),
            },
        };
        let mut told = Told::default();
        let steps = [step(2, 21, pushed), step(1, 21, opened)];
        let body = crate::told::Fact::Opened(CHANGE.into());
        let commit = crate::told::Fact::Commit(CHANGE.into(), "bbbbbbb2".into());
        assert_eq!(told.wanted(1111, &steps), [commit.clone(), body.clone()]);
        let words = "## Rows say what they did\n\nEach row reads forge.\n\nNo copy is kept.";
        let found = vec![
            (commit, "Fix the fold".into()),
            (body.clone(), words.into()),
        ];
        told.keep(1111, found);
        assert_eq!(
            told.wanted(1111, &steps),
            [body],
            "a change's body can be edited, so it is read again; a commit's message is held"
        );
        let rows = super::rows(&steps, &|_| true, &named, &told);
        assert_eq!(
            rows[0].pieces.last(),
            Some(&Piece::Text("Fix the fold".into()))
        );
        assert!(rows[0].details.is_empty());
        assert_eq!(
            rows[1].pieces.last(),
            Some(&Piece::Text("Rows say what they did".into()))
        );
        assert_eq!(
            rows[1].details,
            [
                vec![Piece::Text("Each row reads forge.".into())],
                vec![Piece::Text("No copy is kept.".into())]
            ]
        );
        assert_eq!(
            told.wanted(1112, &steps).len(),
            2,
            "another task reads its own"
        );
    }

    #[test]
    fn a_review_on_a_linked_change_reads_its_verdict_in_its_tone() {
        let reviewed = What::Happened {
            link: Some(CHANGE.into()),
            happened: Happened::Reviewed {
                verdict: "approve".into(),
            },
        };
        let rows = rows(&[step(1, 56, reviewed)], &named);
        assert_eq!(rows[0].link.as_deref(), Some(CHANGE));
        assert_eq!(
            rows[0].pieces[2],
            Piece::State {
                text: "approve".into(),
                tone: Tone::Good
            }
        );
    }
}
