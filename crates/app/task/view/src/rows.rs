//! The task's steps as lines of its record, the newest first, each in the words a person would say it
//! in: the checks of one commit of a linked change in one line, a run of posts in one linked place in
//! another. What is said in the task's own talk is left to the talk.
use ::task_contract::{Dealt, Happened, Step, What};

use crate::read::status_word;
use crate::told::Told;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Tone {
    #[default]
    Plain,
    Good,
    Bad,
}

/// What a line says was done.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Did {
    Step(What),
    Checks {
        every: usize,
        passed: usize,
        failed: usize,
    },
    Posts(usize),
}

/// One line of the record: who did what and when, what they wrote as they did, and what it links.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub(crate) key: String,
    pub(crate) time: u64,
    pub(crate) by: Option<u64>,
    /// who had it done as them, where they did not do it themselves
    pub(crate) via: Option<u64>,
    pub(crate) did: Did,
    pub(crate) said: Option<String>,
    pub(crate) is_markdown: bool,
    pub(crate) link: Option<String>,
    pub(crate) tone: Tone,
}

impl Entry {
    pub(crate) fn said_by(&self, who: impl Fn(u64) -> String) -> String {
        let via = self.via.map(&who);
        let by = self.by.map(|by| match &via {
            Some(agent) => say!(name_via_agent, name = who(by), agent),
            None => who(by),
        });
        match (&self.did, by) {
            (Did::Step(what), by) => step_said(&by.unwrap_or_default(), what, who),
            (
                Did::Checks {
                    every,
                    passed,
                    failed,
                },
                _,
            ) => checks_said(*every, *passed, *failed),
            (Did::Posts(1), Some(by)) => say!(by_wrote_there, by),
            (Did::Posts(times), Some(by)) => say!(by_wrote_there_times_times, by, times),
            (Did::Posts(times), None) => say!(times_messages_there, times),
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

fn verdict_tone(verdict: &str) -> Tone {
    let verdict = verdict.to_ascii_lowercase().replace([' ', '_'], "");
    match verdict.as_str() {
        "approve" | "approved" => Tone::Good,
        "requestchanges" => Tone::Bad,
        _ => Tone::Plain,
    }
}

pub(crate) fn reviewed(verdict: &str, change: &str) -> String {
    match verdict_tone(verdict) {
        Tone::Good => say!(approved_change, change),
        Tone::Bad => say!(asked_for_more_in_change, change),
        Tone::Plain => say!(commented_on_change, change),
    }
}

fn dealt_said(by: &str, dealt: Dealt, who: impl Fn(u64) -> String) -> String {
    match dealt {
        Dealt::Held(until) => say!(by_put_it_on_hold_until, by, until = who(until)),
        Dealt::Cleared(account) => {
            let of = who(account);
            match of == by {
                true => say!(by_cleared_it_without_answer, by),
                false => say!(by_cleared_it_for_of, by, of),
            }
        }
    }
}

fn happened_said(by: &str, happened: &Happened, who: impl Fn(u64) -> String) -> String {
    if let Some(dealt) = Dealt::of(happened) {
        return dealt_said(by, dealt, who);
    }
    match happened {
        Happened::Opened { .. } => say!(by_opened_code_change, by),
        Happened::Pushed { .. } => say!(by_pushed_to_code_change, by),
        Happened::Reviewed { verdict } | Happened::Review { verdict, .. } => {
            let did = reviewed(verdict, say!(the_code_change));
            say!(by_did, by, did)
        }
        Happened::Merged { .. } => say!(by_merged_code_change, by),
        Happened::Closed => say!(by_closed_code_change, by),
        Happened::Checked { context, state, .. } => {
            let ended = match check_tone(state) {
                Tone::Good => say!(passed),
                Tone::Bad => say!(failed),
                Tone::Plain => match state.as_str() {
                    "pending" => say!(check_pending),
                    "superseded" => say!(check_superseded),
                    other => other,
                },
            };
            say!(by_ran_context_ended, by, context, ended)
        }
        Happened::Said { .. } => say!(by_wrote_there, by),
        Happened::Announced { text, .. } => format!("{by} {text}"),
        Happened::Untold { .. } => say!(by_could_not_tell_who, by),
    }
}

fn step_said(by: &str, what: &What, who: impl Fn(u64) -> String) -> String {
    match what {
        What::Opened(_) => say!(by_opened_task, by),
        What::Now(_) => say!(by_said_where_it_stands, by),
        What::Status(status) => {
            let status = status_word((*status).into());
            say!(by_set_it_to_status, by, status)
        }
        What::Owner(Some(owner)) => say!(by_gave_it_to_owner, by, owner = who(*owner)),
        What::Owner(None) => say!(by_left_it_with_no, by),
        What::Title(_) => say!(by_renamed_it, by),
        What::Linked(_) => say!(by_linked, by),
        What::Unlinked(_) => say!(by_took_link_off, by),
        What::Note(_) => say!(by_noted, by),
        What::Brief(_) => say!(by_wrote_brief, by),
        What::Kind { kind, .. } if kind.is_empty() => say!(by_took_name_off_link, by),
        What::Kind { kind, .. } => say!(by_named_link_kind, by, kind),
        What::Happened { happened, .. } => happened_said(by, happened, who),
        What::Awaits {
            awaited: Some(awaited),
            ..
        } => say!(by_began_to_wait_for, by, awaited = who(*awaited)),
        What::Awaits { awaited: None, .. } => say!(by_began_to_wait, by),
        What::Unawaited(_) => say!(by_stopped_waiting, by),
    }
}

fn checks_said(every: usize, passed: usize, failed: usize) -> String {
    let checks = say!(checks, every);
    match (passed, failed) {
        (passed, 0) if passed == every => {
            say!(checks_passed, checks)
        }
        (0, 0) => say!(checks_started, checks),
        (passed, 0) => say!(passed_of_checks_passed_so, passed, checks),
        (_, failed) if failed == every => {
            say!(checks_failed, checks)
        }
        (_, failed) => say!(failed_of_checks_failed, failed, checks),
    }
}

fn written(what: &What) -> Option<&String> {
    match what {
        What::Opened(title) | What::Title(title) => Some(title),
        What::Now(said) | What::Note(said) => Some(said),
        What::Happened {
            happened: Happened::Untold { refusal },
            ..
        } => Some(refusal),
        _ => None,
    }
}

fn tone(what: &What) -> Tone {
    let What::Happened { happened, .. } = what else {
        return Tone::Plain;
    };
    match happened {
        Happened::Reviewed { verdict } | Happened::Review { verdict, .. } => verdict_tone(verdict),
        Happened::Merged { .. } => Tone::Good,
        Happened::Checked { state, .. } => check_tone(state),
        Happened::Untold { .. } => Tone::Bad,
        _ => Tone::Plain,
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
    let written = written(&step.what).cloned();
    Entry {
        key: format!("step-{}", step.seq),
        time: step.at.time,
        by: Some(step.at.by),
        via: told.via(step.seq),
        did: Did::Step(step.what.clone()),
        said: written.or_else(|| told.of(&step.what).map(str::to_owned)),
        is_markdown: matches!(step.what, What::Now(_) | What::Note(_)),
        link: link_of(&step.what).cloned(),
        tone: tone(&step.what),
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
    let every = last.len();
    let (passed, failed) = (of(Tone::Good).count(), of(Tone::Bad).count());
    let tone = match (passed, failed) {
        (passed, 0) if passed == every => Tone::Good,
        (_, 0) => Tone::Plain,
        (_, _) => Tone::Bad,
    };
    let names: Vec<&str> = of(Tone::Bad).map(|(context, _)| *context).collect();
    Entry {
        key: format!("checks-{commit}-{link}"),
        time: steps.first().map_or(0, |newest| newest.at.time),
        by: None,
        via: None,
        did: Did::Checks {
            every,
            passed,
            failed,
        },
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
    Entry {
        key: format!("said-{}", oldest.seq),
        time: newest.at.time,
        by: by_one.then_some(newest.at.by),
        via: None,
        did: Did::Posts(steps.len()),
        said: None,
        is_markdown: false,
        link: Some(link.to_owned()),
        tone: Tone::Plain,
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
        let who = |account: u64| format!("#{account}");
        let every = read(steps).into_iter();
        every.map(|entry| entry.said_by(who)).collect()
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
            [
                "#21 said where it stands",
                "#18 gave it to #21",
                "#18 linked"
            ]
        );
        let read = read(&steps);
        assert_eq!(read[0].said.as_deref(), Some("Building the list."));
        assert_eq!(read[0].by, Some(21));
        assert_eq!(read[2].link.as_deref(), Some(SPEC));
    }

    #[test]
    fn a_step_an_agent_made_as_its_person_names_both() {
        let mut told = Told::default();
        told.keep(Vec::new(), [(2, 21)].into());
        let steps = [
            step(2, 15, What::Title("Doors".into())),
            step(1, 15, What::Linked(SPEC.into())),
        ];
        let lines = entries(&steps, &told).into_iter();
        let said: Vec<String> = lines
            .map(|entry| entry.said_by(|account| format!("#{account}")))
            .collect();
        assert_eq!(said, ["#15 via #21 renamed it", "#15 linked"]);
    }

    #[test]
    fn what_was_done_to_a_wait_is_said_with_whom_it_is_about() {
        let dealt = |dealt: Dealt| What::Happened {
            link: Some(SPEC.into()),
            happened: dealt.happened("@ducktape-industries/task/1111".into()),
        };
        let steps = [
            step(3, 17, dealt(Dealt::Cleared(15))),
            step(2, 15, dealt(Dealt::Cleared(15))),
            step(1, 21, dealt(Dealt::Held(15))),
        ];
        assert_eq!(
            did(&steps),
            [
                "#17 cleared it off #15’s list without an answer",
                "#15 cleared it without an answer",
                "#21 put it on hold until #15 speaks",
            ]
        );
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
            ["1 of 2 checks failed", "#9 closed the code change"]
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
            [
                "#21 wrote there 2 times",
                "#18 renamed it",
                "2 messages there"
            ]
        );
        assert_eq!(read(&steps)[2].by, None);
    }
}
