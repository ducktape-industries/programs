//! What a conversation's frames come to for a person: each ask its agent heard, the words it answered
//! with, what it did on the way and what was refused. One frame at a time, so what was read is kept.
use std::collections::BTreeSet;

use harness_contract::{Body, Frame, HeardInput, Principal, Said};
use serde_json::Value;
use view::design;

/// Where an ask was said, as its envelope names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct At {
    pub resource: conversations_contract::Resource,
    pub label: Option<conversations_contract::Label>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    pub by: Option<u64>,
    pub name: Option<String>,
    pub text: String,
    pub time: u64,
    pub at: Option<At>,
}

/// What a call did: harness's own tools are known by name, and any other is this tool called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    /// Sent an op to this program.
    Sent(String),
    Wrote,
    Called(String),
}

/// One call of a turn: the id its result comes under, and which of a gather's calls it is.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Call {
    id: String,
    nth: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Step {
    call: Call,
    pub act: Act,
    over: bool,
    pub refused: Option<String>,
}

impl Step {
    fn again(&self, next: &Step) -> bool {
        let alike = self.act == next.act;
        let went_through = self.refused.is_none() && next.refused.is_none();
        alike && went_through
    }
}

/// A step, and the times it was made again right after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Did<'a> {
    pub step: &'a Step,
    pub times: u64,
}

impl Did<'_> {
    pub(crate) fn words(&self) -> String {
        self.step.act.words(self.times)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Posted {
    call: Call,
    text: String,
}

/// One ask, or several said before the first was answered, and what came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub seq: u64,
    pub asked: Vec<Asked>,
    posted: Vec<Posted>,
    pub closing: Option<String>,
    pub steps: Vec<Step>,
    pub until: u64,
}

impl Entry {
    fn at(frame: &Frame) -> Entry {
        Entry {
            seq: frame.seq,
            asked: Vec::new(),
            posted: Vec::new(),
            closing: None,
            steps: Vec::new(),
            until: frame.time,
        }
    }

    fn nths(&self, call: &str) -> BTreeSet<usize> {
        let steps = self.steps.iter().map(|step| &step.call);
        let posted = self.posted.iter().map(|posted| &posted.call);
        let made = steps.chain(posted).filter(|made| made.id == call);
        made.map(|made| made.nth).collect()
    }

    fn refuse(&mut self, call: Call, tool: &str, problem: String) {
        self.posted.retain(|posted| posted.call != call);
        match self.steps.iter_mut().find(|step| step.call == call) {
            Some(step) => {
                step.over = true;
                step.refused = Some(problem);
            }
            None => self.steps.push(Step {
                call,
                act: Act::Called(tool.to_owned()),
                over: true,
                refused: Some(problem),
            }),
        }
    }

    fn came_back(&mut self, call: &str) {
        for step in self.steps.iter_mut().filter(|step| step.call.id == call) {
            step.over = true;
        }
    }

    pub(crate) fn answer(&self) -> Option<&str> {
        let to_somebody = |posted: &&Posted| posted.text.contains("<@");
        let posted = self.posted.iter().rev().find(to_somebody);
        let posted = posted.or(self.posted.last());
        let posted = posted.map(|posted| posted.text.as_str());
        posted.or(self.closing.as_deref())
    }

    pub(crate) fn refused(&self) -> usize {
        let refused = self.steps.iter().filter(|step| step.refused.is_some());
        refused.count()
    }

    pub(crate) fn came_to_anything(&self) -> bool {
        !self.asked.is_empty() || self.answer().is_some() || !self.steps.is_empty()
    }

    pub(crate) fn did(&self, live: bool) -> Vec<Did<'_>> {
        let mut did: Vec<Did> = Vec::new();
        for step in self.steps.iter().filter(|step| step.over || !live) {
            match did.last_mut().filter(|last| last.step.again(step)) {
                Some(last) => last.times += 1,
                None => did.push(Did { step, times: 1 }),
            }
        }
        did
    }

    pub(crate) fn took(&self) -> Option<u64> {
        let asked = self.asked.first()?;
        Some(self.until.saturating_sub(asked.time))
    }
}

impl Act {
    fn of(tool: &str, input: &Value) -> Option<Act> {
        let program = || {
            let program = input.get("program").and_then(Value::as_str)?;
            let name = program.rsplit('/').next().unwrap_or(program);
            Some(name.to_owned())
        };
        let called = || Act::Called(tool.to_owned());
        Some(match tool {
            "post" | "thread_topic" | "wait_for" | "wait_list" | "wait_cancel" | "schedule_run"
            | "schedule_list" | "schedule_cancel" | "chat_react" => return None,
            "network_call" => program().map_or_else(called, Act::Sent),
            "files_write" | "files_edit" | "files_move" | "files_remove" => Act::Wrote,
            _ => called(),
        })
    }

    fn words(&self, times: u64) -> String {
        let some = |one: &str, many: &str| design::plural(times, one, many);
        match (self, times) {
            (Act::Sent(program), _) => format!("Sent {} to {program}", some("op", "ops")),
            (Act::Wrote, _) => format!("Made {} to files", some("change", "changes")),
            (Act::Called(tool), 1) => named(tool),
            (Act::Called(tool), _) => format!("{}, {times} times", named(tool)),
        }
    }
}

fn named(tool: &str) -> String {
    crate::words::upper_first(&tool.replace('_', " "))
}

/// The entries of the frames folded so far, and the seq of the frame to fold next.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Entries {
    pub all: Vec<Entry>,
    pub next: u64,
}

impl Entries {
    pub(crate) fn fold(&mut self, frames: &[Frame]) {
        let next = self.next;
        for frame in frames.iter().filter(|frame| frame.seq >= next) {
            self.next = frame.seq + 1;
            self.one(frame);
        }
    }

    fn one(&mut self, frame: &Frame) {
        match &frame.body {
            Body::Heard { items } => {
                let asked = items.iter().map(|item| heard(item, frame.time)).collect();
                self.ask(frame, asked);
            }
            #[allow(deprecated)]
            Body::Post { author, text } | Body::Light { author, text } => {
                let asked = Asked {
                    by: account(author),
                    name: None,
                    text: text.clone(),
                    time: frame.time,
                    at: None,
                };
                self.ask(frame, vec![asked]);
            }
            Body::Turn { said, .. } => self.turn(frame, said),
            Body::Refused {
                call,
                tool,
                problem,
            } => self.refused(frame, call, tool, problem),
            Body::Result {
                call,
                tool,
                text,
                failed: true,
            }
            | Body::Arrived {
                call,
                tool,
                text,
                failed: true,
            } => {
                self.came_back(frame, call);
                self.refused(frame, call, tool, text);
            }
            Body::Result { call, .. } | Body::Arrived { call, .. } | Body::Read { call, .. } => {
                self.came_back(frame, call)
            }
            Body::Receipt { .. }
            | Body::Notice { .. }
            | Body::Compaction { .. }
            | Body::Harness { .. } => {}
        }
    }

    fn ask(&mut self, frame: &Frame, asked: Vec<Asked>) {
        let still_unanswered = self
            .all
            .last()
            .is_some_and(|entry| !entry.asked.is_empty() && entry.answer().is_none());
        if !still_unanswered {
            self.all.push(Entry::at(frame));
        }
        if let Some(entry) = self.all.last_mut() {
            entry.asked.extend(asked);
            entry.until = frame.time;
        }
    }

    fn current(&mut self, frame: &Frame) -> &mut Entry {
        if self.all.is_empty() {
            self.all.push(Entry::at(frame));
        }
        let last = self.all.len() - 1;
        let entry = &mut self.all[last];
        entry.until = frame.time;
        entry
    }

    fn turn(&mut self, frame: &Frame, said: &[Said]) {
        let entry = self.current(frame);
        let mut called = false;
        let mut words = Vec::new();
        for said in said {
            match said {
                Said::Text(text) | Said::Cited { text, .. } => words.push(text.as_str()),
                Said::ToolUse { id, name, input } => {
                    called = true;
                    let input = serde_json::from_str(input).unwrap_or(Value::Null);
                    use_tool(entry, id, name, &input);
                }
                Said::ServerToolUse { id, name, .. } => {
                    use_tool(entry, id, name, &Value::Null);
                    entry.came_back(id);
                }
                _ => {}
            }
        }
        let words = words.concat();
        let closes = !called && !words.trim().is_empty();
        if closes {
            entry.closing = Some(words);
        }
    }

    fn made(&self, call: &str) -> Option<usize> {
        let made_it = |entry: &Entry| !entry.nths(call).is_empty();
        self.all.iter().rposition(made_it)
    }

    fn came_back(&mut self, frame: &Frame, call: &str) {
        if let Some(at) = self.made(call) {
            let entry = &mut self.all[at];
            entry.came_back(call);
            entry.until = entry.until.max(frame.time);
        }
    }

    fn refused(&mut self, frame: &Frame, call: &str, tool: &str, problem: &str) {
        let entry = match self.made(call) {
            Some(at) => &mut self.all[at],
            None => self.current(frame),
        };
        entry.until = entry.until.max(frame.time);
        for (nth, tool, problem) in refusals(entry.nths(call), tool, problem) {
            let call = Call {
                id: call.to_owned(),
                nth,
            };
            entry.refuse(call, &tool, problem);
        }
    }
}

fn refusals(made: BTreeSet<usize>, tool: &str, problem: &str) -> Vec<(usize, String, String)> {
    let answered: Option<Value> = serde_json::from_str(problem).ok();
    let results = answered.as_ref().and_then(|answer| answer.get("results"));
    let Some(results) = results.and_then(Value::as_array) else {
        let whole = |nth| (nth, tool.to_owned(), problem.trim().to_owned());
        return match made.is_empty() {
            true => vec![whole(0)],
            false => made.into_iter().map(whole).collect(),
        };
    };
    let said = |result: &Value, key: &str| {
        let said = result.get(key).and_then(Value::as_str);
        said.unwrap_or_default().trim().to_owned()
    };
    let each = results.iter().enumerate();
    each.filter(|(_, result)| result.get("failed") == Some(&Value::Bool(true)))
        .map(|(nth, result)| (nth, said(result, "tool"), said(result, "text")))
        .collect()
}

fn use_tool(entry: &mut Entry, id: &str, name: &str, input: &Value) {
    if name != "gather" {
        return use_one(entry, id, 0, name, input);
    }
    let calls = input.get("calls").and_then(Value::as_array);
    for (nth, call) in calls.into_iter().flatten().enumerate() {
        let tool = call.get("tool").and_then(Value::as_str).unwrap_or(name);
        let input = call.get("input").unwrap_or(&Value::Null);
        use_one(entry, id, nth, tool, input);
    }
}

fn use_one(entry: &mut Entry, id: &str, nth: usize, name: &str, input: &Value) {
    let call = Call {
        id: id.to_owned(),
        nth,
    };
    if name == "post" {
        let text = input.get("text").and_then(Value::as_str);
        if let Some(text) = text.filter(|text| !text.trim().is_empty()) {
            entry.posted.push(Posted {
                call: call.clone(),
                text: text.to_owned(),
            });
        }
    }
    if let Some(act) = Act::of(name, input) {
        entry.steps.push(Step {
            call,
            act,
            over: false,
            refused: None,
        });
    }
}

fn account(author: &Principal) -> Option<u64> {
    match author {
        Principal::Account(number) => Some(*number),
        Principal::Root => None,
    }
}

fn heard(item: &HeardInput, time: u64) -> Asked {
    let told = &item.envelope;
    Asked {
        by: account(&told.author),
        name: Some(told.name.clone()),
        text: told.text.clone(),
        time,
        at: Some(At {
            resource: told.place.resource.clone(),
            label: told.place.label.clone(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harness::{Stop, Usage};

    fn frame(seq: u64, body: Body) -> Frame {
        Frame {
            seq,
            height: seq,
            time: seq * 1_000,
            body,
        }
    }

    #[allow(deprecated)]
    fn asked(seq: u64, text: &str) -> Frame {
        let author = Principal::Account(7);
        let text = text.to_owned();
        frame(seq, Body::Post { author, text })
    }

    fn turn(seq: u64, said: Vec<Said>) -> Frame {
        frame(
            seq,
            Body::Turn {
                model: "m".into(),
                config: harness::BlobId::Sha256([0; 32]),
                said,
                stop: Stop::EndTurn,
                usage: Usage::default(),
            },
        )
    }

    fn tool(id: &str, name: &str, input: &str) -> Said {
        Said::ToolUse {
            id: id.into(),
            name: name.into(),
            input: input.into(),
        }
    }

    fn done(entry: &Entry, live: bool) -> Vec<String> {
        entry.did(live).iter().map(Did::words).collect()
    }

    fn folded(frames: &[Frame]) -> Vec<Entry> {
        let mut entries = Entries::default();
        entries.fold(frames);
        entries.all
    }

    #[test]
    fn an_ask_and_the_post_that_answers_it_are_one_entry_with_what_was_done() {
        let entries = folded(&[
            asked(1, "Relink the three repos"),
            turn(
                2,
                vec![
                    Said::Text("Reading first.".into()),
                    tool("a", "network_query", "{}"),
                    tool(
                        "b",
                        "gather",
                        r#"{"calls":[{"tool":"network_call","input":{"program":"ownership"}},{"tool":"network_call","input":{"program":"ownership"}}]}"#,
                    ),
                ],
            ),
            turn(
                3,
                vec![tool("c", "post", r#"{"text":"All three are sent."}"#)],
            ),
            turn(4, vec![Said::Text("Nothing is left.".into())]),
        ]);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].asked[0].text, "Relink the three repos");
        assert_eq!(entries[0].answer(), Some("All three are sent."));
        assert_eq!(
            done(&entries[0], false),
            ["Network query", "Sent 2 ops to ownership"]
        );
    }

    #[test]
    fn a_step_is_done_once_its_result_is_back_and_the_same_one_again_is_counted() {
        let read = |id: &str| tool(id, "forge_read", "{}");
        let back = |seq: u64, call: &str| {
            let body = Body::Result {
                call: call.into(),
                tool: "forge_read".into(),
                text: "ok".into(),
                failed: false,
            };
            frame(seq, body)
        };
        let mut entries = Entries::default();
        entries.fold(&[
            asked(1, "Read them"),
            turn(2, vec![read("a"), read("b")]),
            back(3, "a"),
        ]);
        assert_eq!(done(&entries.all[0], true), ["Forge read"]);
        entries.fold(&[back(4, "b")]);
        assert_eq!(done(&entries.all[0], true), ["Forge read, 2 times"]);
        assert_eq!(entries.all[0].took(), Some(3_000));
    }

    #[test]
    fn a_tool_that_is_not_harnesss_own_is_a_tool_called_whatever_its_name() {
        let entries = folded(&[
            asked(1, "go"),
            turn(
                2,
                vec![
                    tool("a", "weather_read", "{}"),
                    tool("b", "bash_garage", "{}"),
                    tool("c", "files_write", "{}"),
                ],
            ),
        ]);
        assert_eq!(
            done(&entries[0], false),
            ["Weather read", "Bash garage", "Made 1 change to files"]
        );
    }

    #[test]
    fn a_record_left_after_the_answer_does_not_stand_for_it() {
        let entries = folded(&[
            asked(1, "Tidy the branches"),
            turn(
                2,
                vec![tool("a", "post", r#"{"text":"<@18> They are gone."}"#)],
            ),
            turn(3, vec![tool("b", "post", r#"{"text":"Evidence record"}"#)]),
        ]);
        assert_eq!(entries[0].answer(), Some("<@18> They are gone."));
    }

    #[test]
    fn an_ask_before_the_answer_joins_the_first_and_one_after_it_opens_another() {
        let entries = folded(&[
            asked(1, "one"),
            asked(2, "two"),
            turn(3, vec![Said::Text("Both.".into())]),
            asked(4, "three"),
        ]);
        let asked: Vec<usize> = entries.iter().map(|entry| entry.asked.len()).collect();
        assert_eq!(asked, [2, 1]);
        assert_eq!(entries[1].answer(), None);
    }

    #[test]
    fn a_refused_call_is_the_step_that_made_it_with_its_reason() {
        let entries = folded(&[
            asked(1, "go"),
            turn(
                2,
                vec![tool("a", "network_call", r#"{"program":"x/pages"}"#)],
            ),
            frame(
                3,
                Body::Refused {
                    call: "a".into(),
                    tool: "network_call".into(),
                    problem: "unauthorized\n".into(),
                },
            ),
        ]);
        assert_eq!(entries[0].refused(), 1);
        assert_eq!(entries[0].steps[0].refused.as_deref(), Some("unauthorized"));
        assert_eq!(done(&entries[0], false), ["Sent 1 op to pages"]);
    }

    #[test]
    fn a_call_refused_before_it_ran_is_over_while_its_ask_is_still_worked_on() {
        let sent = |id: &str| tool(id, "network_call", r#"{"program":"x/pages"}"#);
        let entries = folded(&[
            asked(1, "go"),
            turn(2, vec![sent("a"), sent("b")]),
            refused(3, "a", "network_call", "unauthorized"),
        ]);
        let live = entries[0].did(true);
        let live: Vec<_> = live.iter().map(|did| did.step.refused.as_deref()).collect();
        assert_eq!(live, [Some("unauthorized")]);
        assert_eq!(entries[0].did(false).len(), 2);
    }

    fn refused(seq: u64, call: &str, tool: &str, problem: &str) -> Frame {
        let (call, tool) = (call.to_owned(), tool.to_owned());
        let problem = problem.to_owned();
        frame(
            seq,
            Body::Refused {
                call,
                tool,
                problem,
            },
        )
    }

    #[test]
    fn a_post_that_was_refused_answers_nobody() {
        let mut entries = Entries::default();
        entries.fold(&[
            asked(1, "Tidy the branches"),
            turn(
                2,
                vec![tool("a", "post", r#"{"text":"<@18> They are gone."}"#)],
            ),
            refused(3, "a", "post", "place: no such room"),
        ]);
        assert_eq!(entries.all[0].answer(), None);
        assert_eq!(entries.all[0].refused(), 1);
        entries.fold(&[turn(
            4,
            vec![tool("b", "post", r#"{"text":"They are gone."}"#)],
        )]);
        assert_eq!(entries.all[0].answer(), Some("They are gone."));
    }

    #[test]
    fn a_gather_that_fails_in_part_drops_the_post_that_failed_and_keeps_the_one_that_landed() {
        let entries = folded(&[
            asked(1, "Tell both rooms"),
            turn(
                2,
                vec![tool(
                    "a",
                    "gather",
                    r#"{"calls":[{"tool":"post","input":{"text":"One."}},{"tool":"network_call","input":{"program":"chat"}},{"tool":"post","input":{"text":"Two."}}]}"#,
                )],
            ),
            frame(
                3,
                Body::Arrived {
                    call: "a".into(),
                    tool: "gather".into(),
                    text: r#"{"results":[{"tool":"post","text":"ok","failed":false},{"tool":"network_call","text":"ok","failed":false},{"tool":"post","text":"unauthorized","failed":true}]}"#.into(),
                    failed: true,
                },
            ),
        ]);
        assert_eq!(entries[0].answer(), Some("One."));
        assert_eq!(done(&entries[0], false), ["Sent 1 op to chat", "Post"]);
        assert_eq!(entries[0].refused(), 1);
    }

    #[test]
    fn a_result_that_arrives_after_the_next_ask_is_the_earlier_asks() {
        let entries = folded(&[
            asked(1, "one"),
            turn(
                2,
                vec![
                    Said::Text("Posting.".into()),
                    tool("a", "post", r#"{"text":"One."}"#),
                ],
            ),
            asked(3, "two"),
            refused(4, "a", "post", "unauthorized"),
        ]);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].answer(), None);
        assert_eq!(entries[1].refused(), 0);
    }

    #[test]
    fn frames_read_from_the_middle_open_with_an_entry_of_no_known_ask() {
        let mut entries = Entries::default();
        entries.fold(&[turn(40, vec![tool("a", "forge_read", "{}")])]);
        entries.fold(&[
            turn(40, vec![tool("a", "forge_read", "{}")]),
            asked(41, "next"),
        ]);
        assert_eq!(entries.next, 42);
        assert_eq!(entries.all.len(), 2);
        assert!(entries.all[0].asked.is_empty());
        assert_eq!(entries.all[0].steps.len(), 1);
    }
}
