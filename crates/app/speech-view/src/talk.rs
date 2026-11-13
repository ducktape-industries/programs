//! What a call heard and owes: its timeline (each step of person → voice model → agent → voice
//! model), the transcript the agent reads, each delegation with its ask cut from the person's words
//! before it, the agent's replies that answer them, and the audio the service bills.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Who said a transcript fragment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Speaker {
    Person,
    Model,
}

/// One transcript delta as the voice model sent it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fragment {
    pub speaker: Speaker,
    pub start_ms: u64,
    pub text: String,
}

/// A piece of work the voice model handed to the agent, with the ask its transcript holds and what
/// was said since the agent last read the call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delegation {
    pub id: String,
    pub ask: String,
    pub said: Vec<(Speaker, String)>,
}

/// One step of the call as its timeline shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    /// Words one speaker said, joined into a turn.
    Said { speaker: Speaker, text: String },
    /// The voice model handed work to the agent.
    Asked { delegation: String, ask: String },
    /// The agent's reply: its first paragraph, spoken, and the rest.
    Answered { first: String, rest: String },
    /// Something went wrong: what failed, in a word, and the sentence.
    Problem { what: String, sentence: String },
    /// The call ended, and why.
    Ended { reason: String },
}

/// A step at its place on the session's timeline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub at_ms: u64,
    pub step: Step,
}

/// One data-channel event as it crossed: sent by the app, or received from the service.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Raw {
    pub sent: bool,
    pub text: String,
}

impl Raw {
    pub fn kind(&self) -> String {
        serde_json::from_str::<Value>(&self.text)
            .ok()
            .and_then(|event| event["type"].as_str().map(str::to_owned))
            .unwrap_or_else(|| "(not JSON)".to_owned())
    }
}

/// What one received event means to the call beyond its timeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    Nothing,
    Billed,
    Delegated(Delegation),
    Closed(String),
}

/// The call's words, steps, open work and billed audio.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Talk {
    pub fragments: Vec<Fragment>,
    cut: usize,
    posted: usize,
    pub open: Vec<Delegation>,
    pub rows: Vec<Row>,
    pub raw: Vec<Raw>,
    pub billed_ms: u64,
    now_ms: u64,
}

impl Talk {
    pub fn heard(&mut self, event: &str) -> Heard {
        self.raw.push(Raw {
            sent: false,
            text: event.to_owned(),
        });
        let Ok(event) = serde_json::from_str::<Value>(event) else {
            return Heard::Nothing;
        };
        match event["type"].as_str() {
            Some("session.input_transcript.delta") => self.said(Speaker::Person, &event),
            Some("session.output_transcript.delta") => self.said(Speaker::Model, &event),
            Some("session.delegation.created") => self.delegated(&event),
            Some("session.usage.updated") => {
                self.billed(&event);
                Heard::Billed
            }
            Some("session.closed") => {
                self.billed(&event);
                let reason = event["reason"].as_str().unwrap_or("closed");
                Heard::Closed(reason.to_owned())
            }
            Some("error") => {
                let message = event["error"]["message"].as_str();
                let sentence = message.unwrap_or("the voice model refused").to_owned();
                self.problem("Voice model", sentence);
                Heard::Nothing
            }
            _ => Heard::Nothing,
        }
    }

    pub fn sent(&mut self, event: &str) {
        self.raw.push(Raw {
            sent: true,
            text: event.to_owned(),
        });
    }

    pub fn problem(&mut self, what: &str, sentence: impl Into<String>) {
        self.push(Step::Problem {
            what: what.to_owned(),
            sentence: sentence.into(),
        });
    }

    pub fn ended(&mut self, reason: &str) {
        self.push(Step::Ended {
            reason: reason.to_owned(),
        });
    }

    fn push(&mut self, step: Step) {
        let at_ms = self.now_ms;
        self.rows.push(Row { at_ms, step });
    }

    fn billed(&mut self, event: &Value) {
        let seconds = event["usage"]["seconds"].as_f64();
        if let Some(seconds) = seconds.filter(|seconds| seconds.is_finite()) {
            self.billed_ms = (seconds.max(0.) * 1000.).round() as u64;
        }
    }

    fn said(&mut self, speaker: Speaker, event: &Value) -> Heard {
        let text = event["delta"].as_str().unwrap_or_default();
        let start_ms = event["start_ms"].as_u64().unwrap_or(self.now_ms);
        let end_ms = event["end_ms"].as_u64().unwrap_or(start_ms);
        self.now_ms = self.now_ms.max(end_ms);
        if text.is_empty() {
            return Heard::Nothing;
        }
        self.fragments.push(Fragment {
            speaker,
            start_ms,
            text: text.to_owned(),
        });
        let joins = matches!(
            self.rows.last(),
            Some(Row { step: Step::Said { speaker: last, .. }, .. }) if *last == speaker
        );
        match (joins, self.rows.last_mut()) {
            (
                true,
                Some(Row {
                    step: Step::Said { text: said, .. },
                    ..
                }),
            ) => said.push_str(text),
            _ => self.rows.push(Row {
                at_ms: start_ms,
                step: Step::Said {
                    speaker,
                    text: text.to_owned(),
                },
            }),
        }
        Heard::Nothing
    }

    fn delegated(&mut self, event: &Value) -> Heard {
        let to_the_client = event["delegation"]["target"].as_str() == Some("client");
        let Some(id) = event["delegation"]["id"].as_str().filter(|_| to_the_client) else {
            return Heard::Nothing;
        };
        let offset = event["offset_ms"].as_u64().unwrap_or(u64::MAX);
        let before = self.fragments[self.cut..]
            .iter()
            .take_while(|fragment| fragment.start_ms <= offset)
            .count();
        let asked = &self.fragments[self.cut..self.cut + before];
        let ask = words(
            asked
                .iter()
                .filter(|fragment| fragment.speaker == Speaker::Person),
        );
        self.cut += before;
        let said = turns(&self.fragments[self.posted.min(self.cut)..self.cut]);
        self.posted = self.posted.max(self.cut);
        let delegation = Delegation {
            id: id.to_owned(),
            ask: ask.clone(),
            said,
        };
        let at_ms = match offset {
            u64::MAX => self.now_ms,
            offset => offset,
        };
        self.rows.push(Row {
            at_ms,
            step: Step::Asked {
                delegation: id.to_owned(),
                ask,
            },
        });
        self.open.push(delegation.clone());
        Heard::Delegated(delegation)
    }

    pub fn replied(&mut self, first: &str, rest: &str) -> Vec<String> {
        let answered = std::mem::take(&mut self.open);
        let Some((newest, older)) = answered.split_last() else {
            return Vec::new();
        };
        self.push(Step::Answered {
            first: first.to_owned(),
            rest: rest.to_owned(),
        });
        let mut events: Vec<String> = older
            .iter()
            .map(|delegation| {
                json!({
                    "type": "session.thinking.append",
                    "delegation_id": delegation.id,
                    "content": first,
                })
                .to_string()
            })
            .collect();
        let speak = json!({
            "type": "session.commentary.append",
            "delegation_id": newest.id,
            "content": first,
        });
        events.push(speak.to_string());
        events
    }

    pub fn unposted(&mut self) -> Vec<(Speaker, String)> {
        let said = turns(&self.fragments[self.posted..]);
        self.posted = self.fragments.len();
        said
    }

    pub fn turns(&self) -> Vec<(Speaker, String)> {
        turns(&self.fragments)
    }
}

pub fn closed_because(reason: &str, agent: &str) -> String {
    match reason {
        "close_requested" => "You hung up".to_owned(),
        "expired" => "The session reached its time limit".to_owned(),
        "content" => "The safety filter stopped it".to_owned(),
        "remote_hangup" => format!("{agent} hung up"),
        "connection_lost" => "The connection was lost".to_owned(),
        other => other.to_owned(),
    }
}

pub fn first_paragraph(text: &str) -> String {
    text.trim()
        .split("\n\n")
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn words<'a>(fragments: impl Iterator<Item = &'a Fragment>) -> String {
    fragments
        .map(|fragment| fragment.text.as_str())
        .collect::<String>()
        .trim()
        .to_owned()
}

fn turns(fragments: &[Fragment]) -> Vec<(Speaker, String)> {
    let mut turns: Vec<(Speaker, String)> = Vec::new();
    for fragment in fragments {
        match turns.last_mut() {
            Some((speaker, text)) if *speaker == fragment.speaker => text.push_str(&fragment.text),
            _ => turns.push((fragment.speaker, fragment.text.clone())),
        }
    }
    turns
        .into_iter()
        .map(|(speaker, text)| (speaker, text.trim().to_owned()))
        .filter(|(_, text)| !text.is_empty())
        .collect()
}

fn quoted(said: &[(Speaker, String)]) -> String {
    said.iter()
        .map(|(speaker, text)| {
            let who = match speaker {
                Speaker::Person => "Them",
                Speaker::Model => "Voice",
            };
            format!("> {who}: {text}\n")
        })
        .collect()
}

pub fn post(delegation: &Delegation, session: &str) -> String {
    let mut text = quoted(&delegation.said);
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(&format!(
        "**Voice ask** (call `{session}`): {}\n\nAnswer in this thread: your first paragraph is spoken in the call, so keep it short; the rest stays here. The quoted lines above are the call so far since you last read it. If they asked you to hang up, answer, then close the call (speech `Close {{ session: \"{session}\" }}`), and ring them back (speech `Ring`) once it is done.",
        delegation.ask
    ));
    text
}

pub fn ending_post(said: &[(Speaker, String)], session: &str, reason: &str) -> String {
    let mut text = format!("**Voice call `{session}` ended:** {reason}.");
    if !said.is_empty() {
        text.push_str(" What was said after the last ask:\n");
        text.push_str(&quoted(said));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(speaker: &str, start_ms: u64, delta: &str) -> String {
        json!({ "type": format!("session.{speaker}_transcript.delta"), "start_ms": start_ms, "end_ms": start_ms + 100, "delta": delta }).to_string()
    }

    fn delegated(id: &str, offset_ms: u64) -> String {
        json!({ "type": "session.delegation.created", "offset_ms": offset_ms, "delegation": { "id": id, "type": "delegation", "target": "client" } }).to_string()
    }

    #[test]
    fn an_ask_is_the_persons_words_up_to_the_delegation_and_no_later() {
        let mut talk = Talk::default();
        talk.heard(&said("input", 0, "Hi there."));
        talk.heard(&said("output", 500, "Hello!"));
        talk.heard(&said("input", 1000, " Check the release"));
        talk.heard(&said("input", 1500, " and call me back."));
        talk.heard(&said("input", 4000, " No, Thursday."));
        let Heard::Delegated(first) = talk.heard(&delegated("d1", 2000)) else {
            panic!("a client delegation");
        };
        assert_eq!(first.ask, "Hi there. Check the release and call me back.");
        assert_eq!(
            first.said,
            vec![
                (Speaker::Person, "Hi there.".to_owned()),
                (Speaker::Model, "Hello!".to_owned()),
                (
                    Speaker::Person,
                    "Check the release and call me back.".to_owned()
                ),
            ]
        );
        let Heard::Delegated(second) = talk.heard(&delegated("d2", 4500)) else {
            panic!("a client delegation");
        };
        assert_eq!(second.ask, "No, Thursday.");
        assert_eq!(
            second.said,
            vec![(Speaker::Person, "No, Thursday.".to_owned())]
        );
        assert!(talk.unposted().is_empty());
    }

    #[test]
    fn the_timeline_joins_a_speakers_fragments_and_places_each_step_in_order() {
        let mut talk = Talk::default();
        talk.heard(&said("input", 0, "Did it"));
        talk.heard(&said("input", 200, " ship?"));
        talk.heard(&delegated("d1", 400));
        talk.heard(&said("output", 500, "Asking."));
        talk.replied("It shipped.", "Details here.");
        talk.heard(r#"{"type":"error","error":{"message":"bad event"}}"#);
        let steps: Vec<(u64, Step)> = talk
            .rows
            .iter()
            .map(|row| (row.at_ms, row.step.clone()))
            .collect();
        assert_eq!(
            steps,
            vec![
                (
                    0,
                    Step::Said {
                        speaker: Speaker::Person,
                        text: "Did it ship?".into()
                    }
                ),
                (
                    400,
                    Step::Asked {
                        delegation: "d1".into(),
                        ask: "Did it ship?".into()
                    }
                ),
                (
                    500,
                    Step::Said {
                        speaker: Speaker::Model,
                        text: "Asking.".into()
                    }
                ),
                (
                    600,
                    Step::Answered {
                        first: "It shipped.".into(),
                        rest: "Details here.".into()
                    }
                ),
                (
                    600,
                    Step::Problem {
                        what: "Voice model".into(),
                        sentence: "bad event".into()
                    }
                ),
            ]
        );
    }

    #[test]
    fn a_reply_speaks_its_first_paragraph_for_the_newest_delegation_and_closes_the_older() {
        let mut talk = Talk::default();
        talk.heard(&delegated("d1", 0));
        talk.heard(&delegated("d2", 0));
        let events = talk.replied("It shipped this morning.", "Change 821.");
        let events: Vec<Value> = events
            .iter()
            .map(|event| serde_json::from_str(event).unwrap())
            .collect();
        assert_eq!(events[0]["type"], "session.thinking.append");
        assert_eq!(events[0]["delegation_id"], "d1");
        assert_eq!(events[1]["type"], "session.commentary.append");
        assert_eq!(events[1]["delegation_id"], "d2");
        assert_eq!(events[1]["content"], "It shipped this morning.");
        assert!(talk.open.is_empty());
        assert!(talk.replied("late", "").is_empty());
    }

    #[test]
    fn usage_and_the_close_carry_the_billed_audio_and_the_close_says_why() {
        let mut talk = Talk::default();
        talk.heard(r#"{"type":"session.usage.updated","usage":{"seconds":12.4}}"#);
        assert_eq!(talk.billed_ms, 12_400);
        let closed =
            talk.heard(r#"{"type":"session.closed","reason":"expired","usage":{"seconds":61.25}}"#);
        assert_eq!(closed, Heard::Closed("expired".into()));
        assert_eq!(
            closed_because("expired", "chief"),
            "The session reached its time limit"
        );
        assert_eq!(closed_because("remote_hangup", "chief"), "chief hung up");
        assert_eq!(closed_because("close_requested", "chief"), "You hung up");
        assert_eq!(talk.billed_ms, 61_250);
        assert_eq!(talk.raw.len(), 2);
        assert_eq!(talk.raw[1].kind(), "session.closed");
    }

    #[test]
    fn delegations_to_other_targets_and_unknown_events_are_nothing_to_the_call() {
        let mut talk = Talk::default();
        let responses = json!({ "type": "session.delegation.created", "offset_ms": 0, "delegation": { "id": "r", "type": "delegation", "target": "responses" } });
        assert_eq!(talk.heard(&responses.to_string()), Heard::Nothing);
        assert_eq!(talk.heard("not json"), Heard::Nothing);
        assert!(talk.rows.is_empty());
        assert_eq!(talk.raw.len(), 2);
    }

    #[test]
    fn the_posts_carry_the_call_so_far_the_ask_and_what_was_said_after_it() {
        let delegation = Delegation {
            id: "d1".into(),
            ask: "Check the release.".into(),
            said: vec![(Speaker::Model, "Sure.".into())],
        };
        let text = post(&delegation, "18.ab12");
        assert!(
            text.starts_with(
                "> Voice: Sure.\n\n**Voice ask** (call `18.ab12`): Check the release."
            )
        );
        assert!(text.contains("Close { session: \"18.ab12\" }"));
        let ending = ending_post(&[(Speaker::Person, "Thanks.".into())], "18.ab12", "hung up");
        assert_eq!(
            ending,
            "**Voice call `18.ab12` ended:** hung up. What was said after the last ask:\n> Them: Thanks.\n"
        );
    }
}
