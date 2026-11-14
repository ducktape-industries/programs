//! What a call heard and owes: its timeline (each step of person → voice model → agent → voice
//! model), its transcript, each ask the voice hands the agent through `ask_chief`, the agent's
//! replies that answer them, and the audio the service bills.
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delegation {
    pub id: String,
    pub ask: String,
    #[serde(default)]
    pub intent: Option<String>,
    #[serde(default)]
    pub opinion: Option<String>,
    #[serde(default)]
    pub huddle: Option<Asked>,
}

/// Who asked an ask in a huddle, the last people the call heard speaking, and who was in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    pub by: Vec<String>,
    pub here: Vec<String>,
}

pub const ASK_CHIEF: &str = "ask_chief";
pub const HANG_UP: &str = "hang_up";
const TAKEN: &str = "Chief has the ask and is on it. Say in one short sentence that you asked chief; chief's answer comes later.";
const NO_QUESTION: &str = "The ask reached chief with no question. Call ask_chief again with the question in your own words.";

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
    Reply(Vec<String>),
    HangUp,
    Closed(String),
}

/// The call's words, steps, open work and billed audio.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Talk {
    pub fragments: Vec<Fragment>,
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
            Some("response.event") => self.called(&event),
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

    fn called(&mut self, envelope: &Value) -> Heard {
        let event = &envelope["event"];
        let item = &event["item"];
        let finished = event["type"] == "response.output_item.done";
        let called = finished && item["type"] == "function_call";
        let function = item["name"].as_str().filter(|_| called);
        if function == Some(HANG_UP) {
            return Heard::HangUp;
        }
        let asks_chief = function == Some(ASK_CHIEF);
        let Some(call_id) = item["call_id"].as_str().filter(|_| asks_chief) else {
            return Heard::Nothing;
        };
        let arguments: Value = item["arguments"]
            .as_str()
            .and_then(|arguments| serde_json::from_str(arguments).ok())
            .unwrap_or_default();
        let field = |name: &str| {
            arguments[name]
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let Some(ask) = field("question") else {
            self.problem(
                "Voice model",
                "the voice model asked chief without a question",
            );
            return Heard::Reply(called_back(call_id, NO_QUESTION));
        };
        let delegation = Delegation {
            id: call_id.to_owned(),
            ask,
            intent: field("intent"),
            opinion: field("opinion"),
            huddle: None,
        };
        self.asked(self.now_ms, delegation)
    }

    fn asked(&mut self, at_ms: u64, delegation: Delegation) -> Heard {
        self.rows.push(Row {
            at_ms,
            step: Step::Asked {
                delegation: delegation.id.clone(),
                ask: delegation.ask.clone(),
            },
        });
        self.open.push(delegation.clone());
        Heard::Delegated(delegation)
    }

    pub fn replied(&mut self, first: &str, rest: &str) -> Vec<String> {
        if std::mem::take(&mut self.open).is_empty() {
            return Vec::new();
        }
        self.push(Step::Answered {
            first: first.to_owned(),
            rest: rest.to_owned(),
        });
        let speak = json!({
            "type": "session.commentary.append",
            "delegation_id": Value::Null,
            "content": first,
        });
        vec![speak.to_string()]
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

pub fn taken(delegation: &Delegation) -> Vec<String> {
    called_back(&delegation.id, TAKEN)
}

fn called_back(call_id: &str, output: &str) -> Vec<String> {
    let output = json!({
        "type": "response.item.create",
        "item": { "type": "function_call_output", "call_id": call_id, "output": output },
    });
    vec![
        output.to_string(),
        json!({ "type": "response.create" }).to_string(),
    ]
}

pub fn post(delegation: &Delegation, session: &str) -> String {
    let mut text = format!("**Voice ask** (call `{session}`): {}", delegation.ask);
    if let Some(intent) = &delegation.intent {
        text.push_str(&format!(
            "\n\n**What they want, as the voice reads it:** {intent}"
        ));
    }
    if let Some(opinion) = &delegation.opinion {
        text.push_str(&format!("\n\n**The voice's view:** {opinion}"));
    }
    if let Some(asked) = &delegation.huddle {
        let by = match asked.by.is_empty() {
            true => "no one the call heard".to_owned(),
            false => asked.by.join(", "),
        };
        text.push_str(&format!("\n\n**Asked by:** {by}"));
        text.push_str(&format!("\n\n**In the huddle:** {}", asked.here.join(", ")));
    }
    text
}

pub fn speakers_cue(speaking: &[String]) -> String {
    let content = match speaking {
        [one] => format!("Speaking now: {one}."),
        many => format!("Speaking at once: {}.", many.join(", ")),
    };
    thinking(&content)
}

pub fn huddle_cue(here: &[String]) -> String {
    thinking(&format!(
        "You are in a group huddle with {}. You hear everyone's microphones mixed, and you are told who is speaking whenever that changes. Speak only when someone calls you by name or plainly speaks to you; otherwise stay silent and keep listening. Each ask you hand chief names who asked.",
        here.join(", ")
    ))
}

fn thinking(content: &str) -> String {
    json!({ "type": "session.thinking.append", "delegation_id": Value::Null, "content": content })
        .to_string()
}

pub fn root_post(session: &str) -> String {
    format!(
        "🎙️ Voice call `{session}`\n\nAnswer each ask in this thread: your first paragraph is spoken in the call, so keep it short; the rest stays here. If they ask you to go and do something and call them back, answer, then close the call (speech `Close {{ session: \"{session}\" }}`) and ring them back (speech `Ring`) once it is done."
    )
}

pub fn ending_post(session: &str, reason: &str) -> String {
    format!("**Voice call `{session}` ended:** {reason}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(speaker: &str, start_ms: u64, delta: &str) -> String {
        json!({ "type": format!("session.{speaker}_transcript.delta"), "start_ms": start_ms, "end_ms": start_ms + 100, "delta": delta }).to_string()
    }

    fn asked_chief(call_id: &str, arguments: Value) -> String {
        let item = json!({ "type": "function_call", "call_id": call_id, "name": ASK_CHIEF, "arguments": arguments.to_string() });
        json!({ "type": "response.event", "delegation_id": "r1", "event": { "type": "response.output_item.done", "item": item } }).to_string()
    }

    #[test]
    fn an_ask_chief_call_is_the_voices_own_ask_answered_at_once_and_spoken_on_no_delegation() {
        let mut talk = Talk::default();
        talk.heard(&said("input", 0, "Did it ship? I need it for the demo."));
        let arguments = json!({ "question": " Has the release shipped? ", "intent": "They want to demo it today.", "opinion": "Check the nightly tag." });
        let Heard::Delegated(asked) = talk.heard(&asked_chief("c1", arguments)) else {
            panic!("an ask_chief call");
        };
        assert_eq!(asked.ask, "Has the release shipped?");
        assert_eq!(asked.intent.as_deref(), Some("They want to demo it today."));
        assert_eq!(asked.opinion.as_deref(), Some("Check the nightly tag."));
        let answered: Vec<Value> = taken(&asked)
            .iter()
            .map(|event| serde_json::from_str(event).unwrap())
            .collect();
        assert_eq!(answered[0]["type"], "response.item.create");
        assert_eq!(answered[0]["item"]["call_id"], "c1");
        assert_eq!(answered[1]["type"], "response.create");
        let spoken: Vec<Value> = talk
            .replied("It shipped.", "")
            .iter()
            .map(|event| serde_json::from_str(event).unwrap())
            .collect();
        assert_eq!(spoken.len(), 1);
        assert_eq!(spoken[0]["type"], "session.commentary.append");
        assert_eq!(spoken[0]["delegation_id"], Value::Null);
    }

    #[test]
    fn a_hang_up_call_is_the_call_ending_and_no_ask() {
        let mut talk = Talk::default();
        let item =
            json!({ "type": "function_call", "call_id": "c2", "name": HANG_UP, "arguments": "{}" });
        let done = json!({ "type": "response.event", "delegation_id": "r1", "event": { "type": "response.output_item.done", "item": item } });
        assert_eq!(talk.heard(&done.to_string()), Heard::HangUp);
        let started = json!({ "type": "response.event", "delegation_id": "r1", "event": { "type": "response.output_item.added", "item": item } });
        assert_eq!(talk.heard(&started.to_string()), Heard::Nothing);
        assert!(talk.open.is_empty());
    }

    #[test]
    fn an_ask_chief_call_without_a_question_is_sent_back_and_posts_nothing() {
        let mut talk = Talk::default();
        let Heard::Reply(events) = talk.heard(&asked_chief("c2", json!({ "intent": "unclear" })))
        else {
            panic!("a call sent back");
        };
        let output: Value = serde_json::from_str(&events[0]).unwrap();
        assert_eq!(output["item"]["call_id"], "c2");
        assert!(talk.open.is_empty());
        let other = json!({ "type": "response.event", "event": { "type": "response.output_text.delta", "delta": "hi" } });
        assert_eq!(talk.heard(&other.to_string()), Heard::Nothing);
    }

    #[test]
    fn the_timeline_joins_a_speakers_fragments_and_places_each_step_in_order() {
        let mut talk = Talk::default();
        talk.heard(&said("input", 0, "Did it"));
        talk.heard(&said("input", 200, " ship?"));
        talk.heard(&asked_chief("c1", json!({ "question": "Did it ship?" })));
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
                    300,
                    Step::Asked {
                        delegation: "c1".into(),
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
    fn a_reply_speaks_its_first_paragraph_once_and_answers_every_open_ask() {
        let mut talk = Talk::default();
        talk.heard(&asked_chief("c1", json!({ "question": "Did it ship?" })));
        talk.heard(&asked_chief("c2", json!({ "question": "When?" })));
        let events = talk.replied("It shipped this morning.", "Change 821.");
        let events: Vec<Value> = events
            .iter()
            .map(|event| serde_json::from_str(event).unwrap())
            .collect();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["type"], "session.commentary.append");
        assert_eq!(events[0]["delegation_id"], Value::Null);
        assert_eq!(events[0]["content"], "It shipped this morning.");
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
    fn a_delegation_to_the_backend_and_unknown_events_are_nothing_to_the_call() {
        let mut talk = Talk::default();
        let responses = json!({ "type": "session.delegation.created", "offset_ms": 0, "delegation": { "id": "r", "type": "delegation", "target": "responses" } });
        assert_eq!(talk.heard(&responses.to_string()), Heard::Nothing);
        assert_eq!(talk.heard("not json"), Heard::Nothing);
        assert!(talk.rows.is_empty());
        assert_eq!(talk.raw.len(), 2);
    }

    #[test]
    fn the_posts_carry_the_ask_the_voices_read_and_view_and_never_the_transcript() {
        let delegation = Delegation {
            id: "c1".into(),
            ask: "Check the release.".into(),
            intent: Some("They want to demo it.".into()),
            opinion: Some("Look at the nightly tag.".into()),
            huddle: None,
        };
        let text = post(&delegation, "18.ab12");
        assert_eq!(
            text,
            "**Voice ask** (call `18.ab12`): Check the release.\n\n**What they want, as the voice reads it:** They want to demo it.\n\n**The voice's view:** Look at the nightly tag."
        );
        let root = root_post("18.ab12");
        assert!(
            root.starts_with("🎙️ Voice call `18.ab12`\n\nAnswer each ask in this thread"),
            "{root}"
        );
        assert!(root.contains("Close { session: \"18.ab12\" }"), "{root}");
        assert_eq!(
            ending_post("18.ab12", "hung up"),
            "**Voice call `18.ab12` ended:** hung up."
        );
    }

    #[test]
    fn a_huddle_ask_names_who_asked_and_who_was_there_and_cues_name_each_speaker() {
        let delegation = Delegation {
            id: "c1".into(),
            ask: "Check the release.".into(),
            intent: None,
            opinion: None,
            huddle: Some(Asked {
                by: vec!["eddy (18)".into()],
                here: vec!["eddy (18)".into(), "orthory (15)".into()],
            }),
        };
        assert_eq!(
            post(&delegation, "18.ab12"),
            "**Voice ask** (call `18.ab12`): Check the release.\n\n**Asked by:** eddy (18)\n\n**In the huddle:** eddy (18), orthory (15)"
        );
        let one: Value = serde_json::from_str(&speakers_cue(&["eddy (18)".into()])).unwrap();
        assert_eq!(one["type"], "session.thinking.append");
        assert_eq!(one["content"], "Speaking now: eddy (18).");
        let two = speakers_cue(&["eddy (18)".into(), "orthory (15)".into()]);
        let two: Value = serde_json::from_str(&two).unwrap();
        assert_eq!(two["content"], "Speaking at once: eddy (18), orthory (15).");
        let told: Value = serde_json::from_str(&huddle_cue(&["eddy (18)".into()])).unwrap();
        assert!(
            told["content"]
                .as_str()
                .unwrap()
                .contains("Speak only when someone calls you by name")
        );
    }
}
