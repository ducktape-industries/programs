//! The task's steps as lines of its record, the newest first, each in the words a person would say it
//! in: the checks of one commit of a linked change in one line, a run of posts in one linked place in
//! another. What is said in the task's own talk is left to the talk.
use ::task_contract::{Happened, Step, What};
use view::design::{self, plural};

use crate::read::status_word;
use crate::told::{Told, gist};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Tone {
    #[default]
    Plain,
    Good,
    Bad,
}

/// One line of the record: who did what and when, what they wrote as they did, and what it links.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Entry {
    pub(crate) key: String,
    pub(crate) time: u64,
    pub(crate) by: Option<u64>,
    pub(crate) did: String,
    pub(crate) whom: Option<(u64, &'static str)>,
    pub(crate) said: Option<String>,
    pub(crate) is_markdown: bool,
    pub(crate) link: Option<String>,
    pub(crate) tone: Tone,
}

impl Entry {
    pub(crate) fn said_by(&self, who: impl Fn(u64) -> String) -> String {
        let did = match self.whom {
            Some((whom, after)) => format!("{} {}{after}", self.did, who(whom)),
            None => self.did.clone(),
        };
        match self.by {
            Some(by) => format!("{} {did}", who(by)),
            None => design::capital(&did),
        }
    }
}

fn check_tone(state: &str) -> Tone {
    match state {
        "passed" | "success" => Tone::Good,
        "failed" | "failure" | "errored" | "error" => Tone::Bad,
        _ => Tone::Plain,
    }
}

pub(crate) fn reviewed(verdict: &str) -> (&'static str, Tone) {
    match verdict.to_ascii_lowercase().as_str() {
        "approve" | "approved" => ("approved", Tone::Good),
        "request_changes" | "requestchanges" | "request changes" => {
            ("asked for more in", Tone::Bad)
        }
        _ => ("commented on", Tone::Plain),
    }
}

fn happened(happened: &Happened) -> (String, Option<String>, Tone) {
    let plain = |did: &str| (did.to_owned(), None, Tone::Plain);
    match happened {
        Happened::Opened { .. } => plain("opened a code change"),
        Happened::Pushed { .. } => plain("pushed to the code change"),
        Happened::Reviewed { verdict } | Happened::Review { verdict, .. } => {
            let (did, tone) = reviewed(verdict);
            (format!("{did} the code change"), None, tone)
        }
        Happened::Merged { .. } => ("merged the code change".to_owned(), None, Tone::Good),
        Happened::Closed => plain("closed the code change"),
        Happened::Checked { context, state, .. } => {
            (format!("ran {context}: {state}"), None, check_tone(state))
        }
        Happened::Said { .. } => plain("wrote there"),
        Happened::Announced { text, .. } => plain(text),
        Happened::Untold { refusal } => (
            "could not tell who does it".to_owned(),
            Some(refusal.clone()),
            Tone::Bad,
        ),
    }
}

fn whom(what: &What) -> Option<(u64, &'static str)> {
    match what {
        What::Owner(owner) => owner.map(|owner| (owner, "")),
        What::Awaits { awaited, .. } => awaited.map(|awaited| (awaited, "’s answer")),
        _ => None,
    }
}

fn did(what: &What) -> (String, Option<String>, Tone) {
    let plain = |did: String| (did, None, Tone::Plain);
    let saying = |did: &str, said: &str| (did.to_owned(), Some(said.to_owned()), Tone::Plain);
    match what {
        What::Opened(title) => saying("opened the task", title),
        What::Now(now) => saying("said where it stands", now),
        What::Status(status) => plain(format!("set it to {}", status_word((*status).into()))),
        What::Owner(Some(_)) => plain("gave it to".to_owned()),
        What::Owner(None) => plain("left it with no one".to_owned()),
        What::Title(title) => saying("renamed it", title),
        What::Linked(_) => plain("linked".to_owned()),
        What::Unlinked(_) => plain("took a link off".to_owned()),
        What::Note(note) => saying("noted", note),
        What::Brief(_) => plain("wrote the brief".to_owned()),
        What::Kind { kind, .. } => plain(match kind.is_empty() {
            true => "took the name off a link".to_owned(),
            false => format!("named a link {kind}"),
        }),
        What::Happened { happened: done, .. } => happened(done),
        What::Awaits { awaited, .. } => plain(match awaited {
            Some(_) => "began to wait for".to_owned(),
            None => "began to wait".to_owned(),
        }),
        What::Unawaited(_) => plain("stopped waiting".to_owned()),
    }
}

fn link_of(what: &What) -> Option<&String> {
    match what {
        What::Linked(link)
        | What::Unlinked(link)
        | What::Kind { link, .. }
        | What::Awaits { link, .. }
        | What::Unawaited(link) => Some(link),
        What::Happened { link, .. } => link.as_ref(),
        _ => None,
    }
}

fn one(step: &Step, told: &Told) -> Entry {
    let (did, said, tone) = did(&step.what);
    Entry {
        key: format!("step-{}", step.seq),
        time: step.at.time,
        by: Some(step.at.by),
        did,
        whom: whom(&step.what),
        said: said.or_else(|| gist(told.of(&step.what)?)),
        is_markdown: matches!(step.what, What::Now(_) | What::Note(_)),
        link: link_of(&step.what).cloned(),
        tone,
    }
}

fn checks(steps: &[&Step], link: &str, commit: &str) -> Entry {
    let mut last: Vec<(&str, Tone)> = Vec::new();
    for step in steps {
        if let What::Happened {
            happened: Happened::Checked { context, state, .. },
            ..
        } = &step.what
        {
            let is_known = last.iter().any(|(known, _)| *known == context.as_str());
            if !is_known {
                last.push((context, check_tone(state)));
            }
        }
    }
    let of = |wanted: Tone| last.iter().filter(move |(_, tone)| *tone == wanted);
    let count = last.len();
    let (passed, failed) = (of(Tone::Good).count(), of(Tone::Bad).count());
    let every = plural(count as u64, "check", "checks");
    let (did, tone) = match (passed, failed) {
        (passed, 0) if passed == count => (format!("{every} passed"), Tone::Good),
        (0, 0) => (format!("{every} started"), Tone::Plain),
        (passed, 0) => (format!("{passed} of {every} passed so far"), Tone::Plain),
        (_, failed) if failed == count => (format!("{every} failed"), Tone::Bad),
        (_, failed) => (format!("{failed} of {every} failed"), Tone::Bad),
    };
    let names: Vec<&str> = of(Tone::Bad).map(|(context, _)| *context).collect();
    Entry {
        key: format!("checks-{commit}-{link}"),
        time: steps.first().map_or(0, |newest| newest.at.time),
        by: None,
        did,
        whom: None,
        said: (!names.is_empty()).then(|| names.join(", ")),
        is_markdown: false,
        link: Some(link.to_owned()),
        tone,
    }
}

fn posts(steps: &[&Step], link: &str) -> Entry {
    let newest = steps.first().expect("a run holds a step");
    let oldest = steps.last().expect("a run holds a step");
    let by_one = steps.iter().all(|step| step.at.by == newest.at.by);
    let (by, did) = match (by_one, steps.len()) {
        (true, 1) => (Some(newest.at.by), "wrote there".to_owned()),
        (true, times) => (Some(newest.at.by), format!("wrote there {times} times")),
        (false, times) => (None, format!("{times} messages there")),
    };
    Entry {
        key: format!("said-{}", oldest.seq),
        time: newest.at.time,
        by,
        did,
        link: Some(link.to_owned()),
        ..Entry::default()
    }
}

enum Line<'a> {
    One(&'a Step),
    Checks(&'a str, &'a str, Vec<&'a Step>),
    Posts(&'a str, Vec<&'a Step>),
}

fn is_of_checks(line: &Line<'_>) -> bool {
    matches!(line, Line::Checks(..))
}

fn fold(newest_first: &[Step]) -> Vec<Line<'_>> {
    let mut lines: Vec<Line> = Vec::new();
    for step in newest_first {
        match &step.what {
            What::Happened {
                link: None,
                happened: Happened::Said { .. } | Happened::Announced { .. },
            } => {}
            What::Happened {
                link: Some(link),
                happened: Happened::Said { .. },
            } => {
                let before = lines.iter_mut().rev().find(|line| !is_of_checks(line));
                match before {
                    Some(Line::Posts(place, run)) if *place == link.as_str() => run.push(step),
                    _ => lines.push(Line::Posts(link, vec![step])),
                }
            }
            What::Happened {
                link: Some(link),
                happened: Happened::Checked { commit, .. },
            } => {
                let of_the_commit = lines.iter_mut().find_map(|line| match line {
                    Line::Checks(change, of, run) => {
                        let is_the_same = (*change, *of) == (link.as_str(), commit.as_str());
                        is_the_same.then_some(run)
                    }
                    _ => None,
                });
                match of_the_commit {
                    Some(run) => run.push(step),
                    None => lines.push(Line::Checks(link, commit, vec![step])),
                }
            }
            _ => lines.push(Line::One(step)),
        }
    }
    lines
}

pub(crate) fn entries(newest_first: &[Step], told: &Told) -> Vec<Entry> {
    let lines = fold(newest_first).into_iter();
    lines
        .map(|line| match line {
            Line::One(step) => one(step, told),
            Line::Checks(link, commit, steps) => checks(&steps, link, commit),
            Line::Posts(link, steps) => posts(&steps, link),
        })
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

    fn on_the_change(happened: Happened) -> What {
        What::Happened {
            link: Some(CHANGE.into()),
            happened,
        }
    }

    fn checked(context: &str, state: &str) -> What {
        on_the_change(Happened::Checked {
            commit: "c1".into(),
            context: context.into(),
            state: state.into(),
        })
    }

    fn said_in(link: Option<&str>) -> What {
        What::Happened {
            link: link.map(str::to_owned),
            happened: Happened::Said {
                seq: 1,
                thread: None,
            },
        }
    }

    fn read(steps: &[Step]) -> Vec<Entry> {
        entries(steps, &Told::default())
    }

    fn did(steps: &[Step]) -> Vec<String> {
        read(steps).into_iter().map(|entry| entry.did).collect()
    }

    #[test]
    fn a_step_reads_as_what_was_done_and_what_was_written_with_it() {
        let steps = [
            step(3, 21, What::Now("Building the list.".into())),
            step(2, 18, What::Owner(Some(21))),
            step(1, 18, What::Linked(SPEC.into())),
        ];
        assert_eq!(
            did(&steps),
            ["said where it stands", "gave it to", "linked"]
        );
        let read = read(&steps);
        let said = read[1].said_by(|account| format!("#{account}"));
        assert_eq!(said, "#18 gave it to #21");
        assert_eq!(read[0].said.as_deref(), Some("Building the list."));
        assert_eq!(read[0].by, Some(21));
        assert_eq!(read[2].link.as_deref(), Some(SPEC));
    }

    #[test]
    fn the_checks_of_one_commit_are_one_line_that_says_how_each_ended() {
        let steps = [
            step(5, 9, checked("lint", "passed")),
            step(4, 9, on_the_change(Happened::Closed)),
            step(3, 9, checked("tests", "failed")),
            step(2, 9, checked("lint", "running")),
        ];
        assert_eq!(
            did(&steps),
            ["1 of 2 checks failed", "closed the code change"]
        );
        let read = read(&steps);
        assert_eq!(read[0].said.as_deref(), Some("tests"));
        assert_eq!((read[0].tone, read[0].time), (Tone::Bad, 5));
        assert_eq!(did(&steps[..1]), ["1 check passed"]);
        assert_eq!(did(&steps[3..]), ["1 check started"]);
    }

    #[test]
    fn a_run_of_posts_in_one_place_is_one_line_and_the_tasks_own_talk_is_none() {
        let steps = [
            step(6, 21, said_in(Some(SPEC))),
            step(5, 21, said_in(None)),
            step(4, 21, said_in(Some(SPEC))),
            step(3, 18, What::Title("a".into())),
            step(2, 18, said_in(Some(SPEC))),
            step(1, 21, said_in(Some(SPEC))),
        ];
        assert_eq!(
            did(&steps),
            ["wrote there 2 times", "renamed it", "2 messages there"]
        );
        assert_eq!(read(&steps)[2].by, None);
    }
}
