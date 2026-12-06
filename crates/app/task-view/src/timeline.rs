//! The timeline as a task's steps tell it, oldest first: each step one line, a message of the
//! task's own conversation or a note with its whole text, and the checks on one commit of a linked
//! change folded into one line where the first of them ended.
use std::collections::BTreeMap;

use ::task::{Happened, Step, What};

use crate::read::status_word;

/// One step as read, with the message it posted when it is a message of the task's own.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub step: Step,
    pub said: Option<conversations::MsgRow>,
}

/// One line of the timeline: who wrote it, when, and what it says.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub by: u64,
    pub time: u64,
    pub shape: Shape,
}

/// What a line shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A message in the task's conversation, whole.
    Message(Box<conversations::MsgRow>),
    /// A note, whole.
    Note(String),
    /// NOW became this.
    Now(String),
    /// Anything else in one line, about the link it names.
    Event { what: String, link: Option<String> },
    /// The checks on one commit of a linked change.
    Checks(Checks),
}

/// The checks on one commit of a linked change, each context with its latest state.
#[derive(Clone, Debug, PartialEq)]
pub struct Checks {
    pub link: Option<String>,
    pub commit: String,
    pub latest: Vec<(String, String)>,
}

impl Checks {
    pub fn count(&self, state: &str) -> usize {
        let ended_so = |(_, ended): &&(String, String)| ended.as_str() == state;
        self.latest.iter().filter(ended_so).count()
    }

    pub fn key(&self) -> String {
        format!("{}@{}", self.link.as_deref().unwrap_or(""), self.commit)
    }

    fn record(&mut self, context: &str, state: &str) {
        let known = self.latest.iter_mut().find(|(named, _)| named == context);
        match known {
            Some(latest) => latest.1 = state.to_owned(),
            None => self.latest.push((context.to_owned(), state.to_owned())),
        }
    }
}

pub fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

pub fn said_seq(what: &What) -> Option<u64> {
    match what {
        What::Happened {
            link: None,
            happened: Happened::Said { seq, .. },
        } => Some(*seq),
        _ => None,
    }
}

pub fn lines(newest_first: &[Entry]) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut folded: BTreeMap<(Option<String>, String), usize> = BTreeMap::new();
    for entry in newest_first.iter().rev() {
        let Step { at, what, .. } = &entry.step;
        let shape = match what {
            What::Happened {
                link,
                happened:
                    Happened::Checked {
                        commit,
                        context,
                        state,
                    },
            } => {
                let key = (link.clone(), commit.clone());
                if let Some(place) = folded.get(&key) {
                    if let Shape::Checks(checks) = &mut lines[*place].shape {
                        checks.record(context, state);
                    }
                    continue;
                }
                folded.insert(key, lines.len());
                let mut checks = Checks {
                    link: link.clone(),
                    commit: commit.clone(),
                    latest: Vec::new(),
                };
                checks.record(context, state);
                Shape::Checks(checks)
            }
            What::Note(text) => Shape::Note(text.clone()),
            What::Now(now) => Shape::Now(now.clone()),
            what => match (said_seq(what), &entry.said) {
                (Some(_), Some(row)) => Shape::Message(Box::new(row.clone())),
                _ => Shape::Event {
                    what: words(what),
                    link: link_of(what),
                },
            },
        };
        lines.push(Line {
            by: at.by,
            time: at.time,
            shape,
        });
    }
    lines
}

fn link_of(what: &What) -> Option<String> {
    match what {
        What::Linked(link) | What::Unlinked(link) | What::Kind { link, .. } => Some(link.clone()),
        What::Happened { link, .. } => link.clone(),
        _ => None,
    }
}

fn happened_words(happened: &Happened) -> String {
    match happened {
        Happened::Opened { head } => format!("opened the change at {}", short(head)),
        Happened::Pushed { head } => format!("pushed {}", short(head)),
        Happened::Reviewed { verdict } => format!("reviewed: {verdict}"),
        Happened::Merged { commit } => format!("merged as {}", short(commit)),
        Happened::Closed => "closed the change".to_owned(),
        Happened::Checked { context, state, .. } => format!("{context}: {state}"),
        Happened::Said { .. } => "wrote".to_owned(),
    }
}

fn words(what: &What) -> String {
    match what {
        What::Opened(title) => format!("opened the task: {title}"),
        What::Now(now) => now.clone(),
        What::Status(status) => format!("set the status to {}", status_word((*status).into())),
        What::Owner(Some(owner)) => format!("handed it to account {owner}"),
        What::Owner(None) => "left it without an owner".to_owned(),
        What::Title(title) => format!("renamed it: {title}"),
        What::Linked(_) => "linked".to_owned(),
        What::Unlinked(_) => "unlinked".to_owned(),
        What::Note(note) => note.clone(),
        What::Brief(_) => "changed the brief".to_owned(),
        What::Kind { kind, .. } if kind.is_empty() => "unmarked".to_owned(),
        What::Kind { kind, .. } => format!("marked as {kind}"),
        What::Happened {
            link: Some(_),
            happened: Happened::Said { .. },
        } => "wrote in".to_owned(),
        What::Happened { happened, .. } => happened_words(happened),
    }
}

#[cfg(test)]
mod tests {
    use ::task::Stamp;

    use super::*;

    fn entry(seq: u32, what: What) -> Entry {
        Entry {
            step: Step {
                task: 1111,
                seq,
                at: Stamp {
                    by: 21,
                    height: u64::from(seq),
                    time: u64::from(seq),
                },
                what,
            },
            said: None,
        }
    }

    fn checked(commit: &str, context: &str, state: &str) -> What {
        What::Happened {
            link: Some("duck://duckpond-725bcad1/forge/programs/change/1490".into()),
            happened: Happened::Checked {
                commit: commit.into(),
                context: context.into(),
                state: state.into(),
            },
        }
    }

    #[test]
    fn checks_on_one_commit_fold_into_one_line_where_the_first_ended_with_each_contexts_latest() {
        let newest_first = vec![
            entry(4, checked("bbbbbbb1", "crates", "passed")),
            entry(3, checked("aaaaaaa1", "crates", "passed")),
            entry(2, What::Note("between".into())),
            entry(1, checked("aaaaaaa1", "schema", "passed")),
            entry(0, checked("aaaaaaa1", "crates", "failed")),
        ];
        let lines = lines(&newest_first);
        assert_eq!(lines.len(), 3);
        let Shape::Checks(first) = &lines[0].shape else {
            panic!("{lines:?}");
        };
        assert_eq!(first.commit, "aaaaaaa1");
        assert_eq!(lines[0].time, 0);
        assert_eq!(
            first.latest,
            [
                ("crates".to_owned(), "passed".to_owned()),
                ("schema".to_owned(), "passed".to_owned())
            ]
        );
        assert_eq!((first.count("passed"), first.count("failed")), (2, 0));
        assert_eq!(lines[1].shape, Shape::Note("between".into()));
        let Shape::Checks(second) = &lines[2].shape else {
            panic!("{lines:?}");
        };
        assert_eq!(second.commit, "bbbbbbb1");
    }

    #[test]
    fn a_message_of_the_tasks_own_reads_whole_and_one_not_quoted_is_a_line() {
        let said = What::Happened {
            link: None,
            happened: Happened::Said {
                seq: 9,
                thread: None,
            },
        };
        let lines = lines(&[entry(1, said.clone()), entry(0, said)]);
        let shapes: Vec<&Shape> = lines.iter().map(|line| &line.shape).collect();
        assert_eq!(
            shapes,
            [
                &Shape::Event {
                    what: "wrote".into(),
                    link: None
                },
                &Shape::Event {
                    what: "wrote".into(),
                    link: None
                }
            ]
        );
    }
}
