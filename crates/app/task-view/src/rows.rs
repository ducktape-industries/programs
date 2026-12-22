//! The task's steps as rows of its conversation (`conversations_contract::frame::Row`), newest first: a row a
//! step, checks on one commit of a linked change and a whole run of posts in one linked place each
//! folded into one row under a key that stays, over every step held, and the task's own messages left out.
use std::cmp::Reverse;
use std::collections::BTreeSet;

use ::task_contract::{Happened, Status, Step, What};
use conversations_contract::frame::{Piece, Row, Rows, Tone};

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

fn announced(link: Option<&str>, text: &str) -> Piece {
    match link {
        Some(link) => place(link, &|_| text.to_owned()),
        None => Piece::Text(text.to_owned()),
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
        Happened::Announced { text, .. } => return vec![announced(link, text)],
        Happened::Untold { refusal } => vec![
            Piece::State {
                text: "owner not told".into(),
                tone: Tone::Danger,
            },
            Piece::Text(refusal.clone()),
        ],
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
        What::Awaits { link, awaited } => {
            let mut pieces = vec![Piece::Text("waits on".into()), place(link, label)];
            if let Some(account) = awaited {
                pieces.extend([Piece::Text("for".into()), Piece::Account(*account)]);
            }
            pieces
        }
        What::Unawaited(link) => vec![Piece::Text("stopped waiting on".into()), place(link, label)],
    }
}

fn link_of(what: &What) -> Option<String> {
    match what {
        What::Linked(link)
        | What::Unlinked(link)
        | What::Kind { link, .. }
        | What::Awaits { link, .. }
        | What::Unawaited(link) => Some(link.clone()),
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
    Row {
        key: format!("checks-{commit}-{link}"),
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
    let oldest = steps.last().expect("a fold holds a step");
    let words = match steps.len() {
        1 => "1 post".to_owned(),
        posts => format!("{posts} posts"),
    };
    Row {
        key: format!("said-{}", oldest.seq),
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
    steps: Vec<Step>,
}

impl Held {
    pub fn page(
        &mut self,
        task: u32,
        steps: Vec<Step>,
        next: Option<Vec<u8>>,
        label: &dyn Fn(&str) -> String,
        told: &Told,
    ) -> Rows {
        if self.task != Some(task) {
            *self = Held {
                task: Some(task),
                ..Held::default()
            };
        }
        let page: BTreeSet<u32> = steps.iter().map(|step| step.seq).collect();
        let reached = page.first().copied().map(u64::from);
        for step in steps {
            let seq = Reverse(step.seq);
            if let Err(at) = self
                .steps
                .binary_search_by_key(&seq, |held| Reverse(held.seq))
            {
                self.steps.insert(at, step);
            }
        }
        let items = rows(&self.steps, &|seq| page.contains(&seq), label, told);
        Rows {
            items,
            next,
            reached,
        }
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
    let mut above: Option<u32> = None;
    for step in newest_first {
        if above.is_some_and(|above| above != step.seq + 1) {
            posts = None;
        }
        let here = said_in(&step.what);
        let checked = matches!(
            &step.what,
            What::Happened {
                link: Some(_),
                happened: Happened::Checked { .. },
            }
        );
        let same_place = posts.as_ref().map(|run| Some(run.link.as_str()) == here);
        let ended = match same_place {
            Some(false) if !checked => posts.take(),
            _ => None,
        };
        if let Some(run) = ended.filter(|_| above == Some(step.seq + 1)) {
            let row = posts_row(&run.steps, &run.link, label);
            rows.push((row, touched(&run.steps, fresh) || fresh(step.seq)));
        }
        match &step.what {
            What::Happened {
                link: None,
                happened: Happened::Said { .. } | Happened::Announced { .. },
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
        above = Some(step.seq);
    }
    if let Some(run) = posts.filter(|_| above == Some(0)) {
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

    fn note(seq: u32) -> Step {
        step(seq, 21, What::Note(format!("note {seq}")))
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

    fn keys(rows: &Rows) -> Vec<&str> {
        rows.items.iter().map(|row| row.key.as_str()).collect()
    }

    fn checks_of(commit: &str) -> String {
        format!("checks-{commit}-{CHANGE}")
    }

    #[test]
    fn a_fold_a_page_edge_cuts_comes_again_whole_under_its_key_as_the_older_page_lands() {
        let mut held = Held::default();
        let newer = vec![
            step(5, 37, checked("aaaaaaa1", "crates", "passed")),
            step(4, 21, What::Note("between".into())),
        ];
        let first = held.page(1111, newer, Some(vec![4]), &named, &Told::default());
        assert_eq!(keys(&first), [checks_of("aaaaaaa1").as_str(), "step-4"]);
        assert_eq!(first.reached, Some(4), "the oldest step the page read");
        let older = vec![
            step(3, 37, checked("aaaaaaa1", "schema", "failed")),
            step(2, 37, checked("aaaaaaa1", "crates", "failed")),
            step(1, 21, What::Note("before".into())),
            step(0, 21, What::Note("opened".into())),
        ];
        let second = held.page(1111, older, None, &named, &Told::default());
        assert_eq!(
            keys(&second),
            [checks_of("aaaaaaa1").as_str(), "step-1", "step-0"],
            "the fold again, whole"
        );
        let fold = &second.items[0];
        assert_eq!(fold.time, 2);
        assert_eq!(fold.details.len(), 2);
        assert!(fold.pieces.contains(&Piece::Count {
            n: 1,
            label: "passed".into(),
            tone: Tone::Good
        }));
        let again = vec![
            step(5, 37, checked("aaaaaaa1", "crates", "passed")),
            note(4),
        ];
        let again = held.page(1111, again, Some(vec![4]), &named, &Told::default());
        assert_eq!(
            keys(&again),
            [checks_of("aaaaaaa1").as_str(), "step-4"],
            "a reader that starts again from the top is answered its page whole"
        );
        assert_eq!(again.items[0], second.items[0], "the fold whole, as held");
        assert_eq!(held.steps.len(), 6, "a step read again is held once");
    }

    #[test]
    fn a_new_step_answers_the_rows_it_touches_whole_and_the_read_held_below() {
        let mut held = Held::default();
        let first = vec![
            step(5, 37, checked("aaaaaaa1", "crates", "failed")),
            note(4),
            note(3),
        ];
        held.page(1111, first, Some(vec![3]), &named, &Told::default());
        let top = vec![
            step(7, 37, checked("aaaaaaa1", "crates", "passed")),
            step(6, 15, said(Some(SPEC), 1)),
            step(5, 37, checked("aaaaaaa1", "crates", "failed")),
            note(4),
        ];
        let again = held.page(1111, top, Some(vec![4]), &named, &Told::default());
        assert_eq!(
            keys(&again),
            [checks_of("aaaaaaa1").as_str(), "said-6", "step-4"]
        );
        assert_eq!(again.next, Some(vec![4]));
        assert!(again.items[0].pieces.contains(&Piece::Count {
            n: 1,
            label: "passed".into(),
            tone: Tone::Good
        }));
        let grown = vec![
            step(8, 17, said(Some(SPEC), 2)),
            step(7, 37, checked("aaaaaaa1", "crates", "passed")),
        ];
        let grown = held.page(1111, grown, Some(vec![7]), &named, &Told::default());
        assert_eq!(
            keys(&grown),
            [checks_of("aaaaaaa1").as_str(), "said-6"],
            "a run that grows keeps its key"
        );
        assert_eq!(grown.items[1].pieces[1], Piece::Text("2 posts".into()));
    }

    #[test]
    fn posts_with_a_gap_between_them_are_two_runs_until_the_gap_is_read() {
        let mut held = Held::default();
        let top = vec![
            step(9, 15, said(Some(SPEC), 4)),
            step(8, 17, said(Some(SPEC), 3)),
        ];
        let top = held.page(1111, top, Some(vec![8]), &named, &Told::default());
        assert!(top.items.is_empty(), "the run may go on below the page");
        let below = vec![
            step(4, 15, said(Some(SPEC), 2)),
            step(3, 17, said(Some(SPEC), 1)),
            note(2),
        ];
        let below = held.page(1111, below, Some(vec![2]), &named, &Told::default());
        assert_eq!(
            keys(&below),
            ["said-3", "step-2"],
            "a gap ends the run above it, unanswered"
        );
        let gap = vec![
            note(7),
            step(6, 15, said(Some(SPEC), 6)),
            step(5, 15, said(Some(SPEC), 5)),
        ];
        let gap = held.page(1111, gap, Some(vec![5]), &named, &Told::default());
        assert_eq!(keys(&gap), ["said-8", "step-7", "said-3"]);
        assert_eq!(gap.items[2].pieces[1], Piece::Text("4 posts".into()));
    }

    #[test]
    fn a_run_of_posts_is_answered_once_the_step_before_it_is_held() {
        let mut held = Held::default();
        let newer = vec![
            step(3, 15, said(Some(SPEC), 2)),
            step(2, 17, said(Some(SPEC), 1)),
        ];
        let cut = held.page(1111, newer, Some(vec![2]), &named, &Told::default());
        assert!(cut.items.is_empty(), "the run may go on below the page");
        let older = held.page(1111, vec![note(1)], Some(vec![1]), &named, &Told::default());
        assert_eq!(keys(&older), ["said-2", "step-1"]);
        assert_eq!(older.items[0].actors, [15, 17]);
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
        assert_eq!(
            keys,
            [
                checks_of("bbbbbbb1").as_str(),
                checks_of("aaaaaaa1").as_str(),
                "step-2"
            ]
        );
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
        assert_eq!(keys, ["said-3", "said-2", "step-1"]);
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
    fn an_announced_step_says_its_own_line_and_one_of_the_tasks_own_conversation_makes_no_row() {
        let line = "change 1490 in programs left its merge line: a conflict";
        let announced = |link: Option<&str>| What::Happened {
            link: link.map(str::to_owned),
            happened: Happened::Announced {
                address: "@ducktape-industries/forge/programs/change/1490".into(),
                kind: "left".into(),
                text: line.into(),
                settles: true,
                asks: true,
                event: Vec::new(),
            },
        };
        let own = step(2, 21, announced(None));
        let linked = step(1, 21, announced(Some(CHANGE)));
        let rows = rows(&[own, linked], &named);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].pieces,
            [Piece::Link {
                text: line.into(),
                href: CHANGE.into()
            }]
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
