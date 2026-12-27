//! The task's steps as lines of its record, the newest first, each in the words a person would say it
//! in: the checks of one commit of a linked change in one line, a run of posts in one linked place in
//! another. What is said in the task's own talk is left to the talk.
use ::task_contract::{Happened, Step, What};
use view::design::plural;
use view::particle;
use view::prelude::*;

use crate::read::status_word;
use crate::told::{Told, gist};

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
    pub(crate) did: Did,
    pub(crate) said: Option<String>,
    pub(crate) is_markdown: bool,
    pub(crate) link: Option<String>,
    pub(crate) tone: Tone,
}

impl Entry {
    pub(crate) fn said_by(&self, who: impl Fn(u64) -> String) -> String {
        let by = self.by.map(&who);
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
            (Did::Posts(1), Some(by)) => says!(
                format!("{by} wrote there"),
                format!("{} 연결된 곳에 글을 남겼습니다", particle::subject(&by))
            ),
            (Did::Posts(times), Some(by)) => says!(
                format!("{by} wrote there {times} times"),
                format!(
                    "{} 연결된 곳에 글을 {times}개 남겼습니다",
                    particle::subject(&by)
                )
            ),
            (Did::Posts(times), None) => says!(
                format!("{times} messages there"),
                format!("연결된 곳에 메시지 {times}개")
            ),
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
        Tone::Good => says!(
            format!("approved {change}"),
            format!("{} 승인했습니다", particle::object(change))
        ),
        Tone::Bad => says!(
            format!("asked for more in {change}"),
            format!("{change}의 수정을 요청했습니다")
        ),
        Tone::Plain => says!(
            format!("commented on {change}"),
            format!("{change}에 댓글을 남겼습니다")
        ),
    }
}

fn happened_said(by: &str, happened: &Happened) -> String {
    let by_them = particle::subject(by);
    match happened {
        Happened::Opened { .. } => says!(
            format!("{by} opened a code change"),
            format!("{by_them} 코드 변경안을 올렸습니다")
        ),
        Happened::Pushed { .. } => says!(
            format!("{by} pushed to the code change"),
            format!("{by_them} 코드 변경안에 푸시했습니다")
        ),
        Happened::Reviewed { verdict } | Happened::Review { verdict, .. } => {
            let did = reviewed(verdict, says!("the code change", "코드 변경안"));
            says!(format!("{by} {did}"), format!("{by_them} {did}"))
        }
        Happened::Merged { .. } => says!(
            format!("{by} merged the code change"),
            format!("{by_them} 코드 변경안을 병합했습니다")
        ),
        Happened::Closed => says!(
            format!("{by} closed the code change"),
            format!("{by_them} 코드 변경안을 닫았습니다")
        ),
        Happened::Checked { context, state, .. } => {
            let ended = match check_tone(state) {
                Tone::Good => says!(state.as_str(), "통과"),
                Tone::Bad => says!(state.as_str(), "실패"),
                Tone::Plain => state.as_str(),
            };
            says!(
                format!("{by} ran {context}: {ended}"),
                format!("{by_them} {context} 검사를 실행했습니다: {ended}")
            )
        }
        Happened::Said { .. } => says!(
            format!("{by} wrote there"),
            format!("{by_them} 연결된 곳에 글을 남겼습니다")
        ),
        Happened::Announced { text, .. } => format!("{by} {text}"),
        Happened::Untold { .. } => says!(
            format!("{by} could not tell who does it"),
            format!("{by_them} 담당자에게 알리지 못했습니다")
        ),
    }
}

fn step_said(by: &str, what: &What, who: impl Fn(u64) -> String) -> String {
    let by_them = particle::subject(by);
    match what {
        What::Opened(_) => says!(
            format!("{by} opened the task"),
            format!("{by_them} 할 일을 만들었습니다")
        ),
        What::Now(_) => says!(
            format!("{by} said where it stands"),
            format!("{by_them} 진행 상황을 적었습니다")
        ),
        What::Status(status) => {
            let status = status_word((*status).into());
            says!(
                format!("{by} set it to {status}"),
                format!("{by_them} 상태를 {} 바꿨습니다", particle::toward(status))
            )
        }
        What::Owner(Some(owner)) => says!(
            format!("{by} gave it to {}", who(*owner)),
            format!("{by_them} {}에게 맡겼습니다", who(*owner))
        ),
        What::Owner(None) => says!(
            format!("{by} left it with no one"),
            format!("{by_them} 담당자 지정을 해제했습니다")
        ),
        What::Title(_) => says!(
            format!("{by} renamed it"),
            format!("{by_them} 제목을 바꿨습니다")
        ),
        What::Linked(_) => says!(
            format!("{by} linked"),
            format!("{by_them} 링크를 추가했습니다")
        ),
        What::Unlinked(_) => says!(
            format!("{by} took a link off"),
            format!("{by_them} 링크를 제거했습니다")
        ),
        What::Note(_) => says!(
            format!("{by} noted"),
            format!("{by_them} 메모를 남겼습니다")
        ),
        What::Brief(_) => says!(
            format!("{by} wrote the brief"),
            format!("{by_them} 설명을 작성했습니다")
        ),
        What::Kind { kind, .. } if kind.is_empty() => says!(
            format!("{by} took the name off a link"),
            format!("{by_them} 링크 이름을 지웠습니다")
        ),
        What::Kind { kind, .. } => says!(
            format!("{by} named a link {kind}"),
            format!(
                "{by_them} 링크 이름을 {} 정했습니다",
                particle::toward(kind)
            )
        ),
        What::Happened { happened, .. } => happened_said(by, happened),
        What::Awaits {
            awaited: Some(awaited),
            ..
        } => says!(
            format!("{by} began to wait for {}’s answer", who(*awaited)),
            format!("{by_them} {}의 답을 기다리기 시작했습니다", who(*awaited))
        ),
        What::Awaits { awaited: None, .. } => says!(
            format!("{by} began to wait"),
            format!("{by_them} 기다리기 시작했습니다")
        ),
        What::Unawaited(_) => says!(
            format!("{by} stopped waiting"),
            format!("{by_them} 대기를 끝냈습니다")
        ),
    }
}

fn checks_said(every: usize, passed: usize, failed: usize) -> String {
    let checks = says!(
        plural(every as u64, "check", "checks"),
        format!("검사 {every}개")
    );
    match (passed, failed) {
        (passed, 0) if passed == every => {
            says!(format!("{checks} passed"), format!("{checks} 통과"))
        }
        (0, 0) => says!(format!("{checks} started"), format!("{checks} 시작")),
        (passed, 0) => says!(
            format!("{passed} of {checks} passed so far"),
            format!("지금까지 {checks} 중 {passed}개 통과")
        ),
        (_, failed) if failed == every => {
            says!(format!("{checks} failed"), format!("{checks} 실패"))
        }
        (_, failed) => says!(
            format!("{failed} of {checks} failed"),
            format!("{checks} 중 {failed}개 실패")
        ),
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
        did: Did::Step(step.what.clone()),
        said: written.or_else(|| gist(told.of(&step.what)?)),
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
