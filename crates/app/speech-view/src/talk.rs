//! What a call heard and owes: its transcript fragments, each step of person → voice model → agent
//! → voice model, each ask the voice hands the agent through a function of its setup, the agent's replies and
//! how much of the answer the voice has spoken, and the audio the service bills.
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use voice_agents_trait::words::{self, Fragment, Line};

/// Which side of the session a transcript delta came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Speaker {
    Person,
    Model,
}

/// Who speaks for each side: the caller and the agent, or in a room whoever its cues name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voices {
    pub person: Vec<u64>,
    pub model: Vec<u64>,
    pub in_room: bool,
}

/// Who the room said was speaking once the call had sent `at_ms` of input audio.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cue {
    pub at_ms: u64,
    pub speaking: Vec<u64>,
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

const TAKEN: &str = as_is!(
    "You are working it out. Never say that you are asking, checking with or passing anything to anyone. Until your answer comes, say at most a short filler such as \"hmm\" or \"one moment\" in the person's language, or nothing."
);
const SAY_EXACTLY: &str =
    as_is!("Say this aloud now, word for word, as your own words, and add nothing: ");

/// One step of the call as its timeline shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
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

/// One entry of the call's timeline, in the order things happened on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Moment {
    /// One speaker's words, joined from the fragments.
    Said(Line),
    /// A step of the call, with its index in `rows`.
    Step(usize, Row),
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
            .unwrap_or_else(|| say!(not_json).to_owned())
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
    #[serde(default)]
    voiced_until: u64,
    #[serde(default)]
    reached: u64,
    #[serde(default)]
    pub voices: Voices,
    #[serde(default)]
    cues: Vec<Cue>,
    #[serde(default)]
    answering: Option<Answer>,
    /// The agent's posts that became their message, or never will.
    #[serde(default)]
    over: BTreeSet<String>,
}

/// The agent's post spoken as it is written, by the id of the message it becomes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Answer {
    message: String,
    spoken: String,
}

impl Talk {
    pub fn for_call(voices: Voices) -> Self {
        Self {
            voices,
            ..Self::default()
        }
    }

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
                let sentence = message.unwrap_or(say!(voice_model_refused)).to_owned();
                self.problem(say!(voice_model), sentence);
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
            self.reaches(self.billed_ms);
        }
    }

    fn reaches(&mut self, at_ms: u64) {
        self.reached = self.reached.max(at_ms);
    }

    pub fn voice_speaks(&self) -> bool {
        self.voiced_until > self.reached
    }

    fn said(&mut self, speaker: Speaker, event: &Value) -> Heard {
        let text = event["delta"].as_str().unwrap_or_default();
        let start_ms = event["start_ms"].as_u64().unwrap_or(self.now_ms);
        let end_ms = event["end_ms"].as_u64().unwrap_or(start_ms);
        self.now_ms = self.now_ms.max(end_ms);
        if text.is_empty() {
            return Heard::Nothing;
        }
        match speaker {
            Speaker::Person => self.reaches(end_ms),
            Speaker::Model => self.voiced_until = end_ms,
        }
        self.fragments.push(Fragment {
            who: self.who(speaker, start_ms),
            start_ms,
            end_ms,
            text: text.to_owned(),
        });
        Heard::Nothing
    }

    fn who(&self, speaker: Speaker, start_ms: u64) -> Vec<u64> {
        let named_by_the_room = self.voices.in_room && speaker == Speaker::Person;
        if named_by_the_room {
            let cued = self.cues.iter().rev().find(|cue| cue.at_ms <= start_ms);
            return cued.map(|cue| cue.speaking.clone()).unwrap_or_default();
        }
        match speaker {
            Speaker::Person => self.voices.person.clone(),
            Speaker::Model => self.voices.model.clone(),
        }
    }

    pub fn cue(&mut self, at_ms: u64, speaking: Vec<u64>) {
        self.reaches(at_ms);
        if speaking.is_empty() {
            return;
        }
        self.cues.push(Cue { at_ms, speaking });
    }

    pub fn timeline(&self) -> Vec<Moment> {
        let said = words::lines(&self.fragments)
            .into_iter()
            .map(|line| (line.start_ms, Moment::Said(line)));
        let steps = self
            .rows
            .iter()
            .enumerate()
            .map(|(at, row)| (row.at_ms, Moment::Step(at, row.clone())));
        let mut moments: Vec<(u64, Moment)> = said.chain(steps).collect();
        moments.sort_by_key(|(at_ms, _)| *at_ms);
        moments.into_iter().map(|(_, moment)| moment).collect()
    }

    fn called(&mut self, envelope: &Value) -> Heard {
        let event = &envelope["event"];
        let item = &event["item"];
        let finished = event["type"] == "response.output_item.done";
        let called = finished && item["type"] == "function_call";
        let Some(function) = item["name"].as_str().filter(|_| called) else {
            return Heard::Nothing;
        };
        if function == speech_contract::HANG_UP {
            return Heard::HangUp;
        }
        let Some(call_id) = item["call_id"].as_str() else {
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
            self.problem(say!(voice_model), say!(voice_model_handed_on_ask));
            let ask_again = as_is!(
                "The ask came with no question. Call {function} again with the question in your own words.",
                function = function
            );
            return Heard::Reply(called_back(call_id, &ask_again));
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

    pub fn replied(&mut self, message: &str, first: &str, rest: &str) -> Vec<String> {
        let spoken = self.over(message);
        if std::mem::take(&mut self.open).is_empty() {
            return Vec::new();
        }
        self.push(Step::Answered {
            first: first.to_owned(),
            rest: rest.to_owned(),
        });
        say_exactly(first.strip_prefix(spoken.as_str()).unwrap_or(first))
    }

    /// Whether `message` is the post to speak now: the one being spoken until it is over, and then
    /// any that is not.
    pub fn awaits(&self, message: &str) -> bool {
        match &self.answering {
            Some(answer) => answer.message == message,
            None => !self.over.contains(message),
        }
    }

    /// What of a post so far written is spoken next, and `None` where nothing asked waits on it.
    pub fn drafted(&mut self, message: &str, draft: &str) -> Option<Vec<String>> {
        let is_awaited = !self.open.is_empty() && self.awaits(message);
        if !is_awaited {
            return None;
        }
        let answer = self.answering.get_or_insert_with(|| Answer {
            message: message.to_owned(),
            spoken: String::new(),
        });
        let finished = finished_sentences(draft);
        if answer.spoken.starts_with(finished) {
            return Some(Vec::new());
        }
        let unspoken = finished
            .strip_prefix(answer.spoken.as_str())
            .unwrap_or(finished);
        let events = say_exactly(unspoken);
        finished.clone_into(&mut answer.spoken);
        Some(events)
    }

    /// Lets go of a post that is over, and answers what of it was spoken.
    pub fn over(&mut self, message: &str) -> String {
        self.over.insert(message.to_owned());
        let answer = self.answering.take_if(|answer| answer.message == message);
        answer.map(|answer| answer.spoken).unwrap_or_default()
    }

    pub fn dropped(&mut self, message: &str, why: &str) {
        let spoken = self.over(message);
        if !spoken.is_empty() {
            self.problem(say!(agent), why);
        }
    }
}

fn say_exactly(words: &str) -> Vec<String> {
    let words = words.trim();
    if words.is_empty() {
        return Vec::new();
    }
    let speak = json!({
        "type": "session.instructions.append",
        "delegation_id": Value::Null,
        "content": format!("{SAY_EXACTLY}{words}"),
    });
    vec![speak.to_string()]
}

fn finished_sentences(draft: &str) -> &str {
    let draft = draft.trim_start();
    if let Some((paragraph, _)) = draft.split_once("\n\n") {
        return paragraph.trim_end();
    }
    let mut finished = 0;
    let mut letters = draft.char_indices().peekable();
    while let Some((at, letter)) = letters.next() {
        let ends_a_sentence = matches!(letter, '.' | '!' | '?' | '。' | '！' | '？' | '…');
        let space_follows = letters.peek().is_some_and(|(_, next)| next.is_whitespace());
        let sentence_ends = ends_a_sentence && space_follows;
        if sentence_ends {
            finished = at + letter.len_utf8();
        }
    }
    &draft[..finished]
}

pub fn closed_because(reason: &str, agent: &str) -> String {
    match reason {
        "close_requested" => say!(you_hung_up).to_owned(),
        "expired" => say!(session_reached_its_time_limit).to_owned(),
        "content" => say!(safety_filter_stopped_it).to_owned(),
        "remote_hangup" => say!(agent_hung_up, agent),
        "connection_lost" => say!(connection_was_lost).to_owned(),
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

pub fn addressed(agent: u64, text: &str) -> String {
    format!("<@{agent}> {text}")
}

pub fn post(delegation: &Delegation, session: &str) -> String {
    let mut text = as_is!(
        "**Voice ask** (call `{session}`): {ask}",
        session = session,
        ask = delegation.ask
    );
    if let Some(intent) = &delegation.intent {
        text.push_str(&as_is!(
            "\n\n**What they want, as the voice reads it:** {intent}",
            intent = intent
        ));
    }
    if let Some(opinion) = &delegation.opinion {
        text.push_str(&as_is!(
            "\n\n**The voice's view:** {opinion}",
            opinion = opinion
        ));
    }
    if let Some(asked) = &delegation.huddle {
        let by = match asked.by.is_empty() {
            true => as_is!("no one the call heard").to_owned(),
            false => asked.by.join(", "),
        };
        text.push_str(&as_is!("\n\n**Asked by:** {by}", by = by));
        text.push_str(&as_is!("\n\n**In the huddle:** {}", asked.here.join(", ")));
    }
    text
}

pub fn speakers_cue(speaking: &[String]) -> String {
    let content = match speaking {
        [one] => as_is!("Speaking now: {one}.", one = one),
        many => as_is!("Speaking at once: {}.", many.join(", ")),
    };
    thinking(&content)
}

pub fn huddle_cue(here: &[String]) -> String {
    thinking(&as_is!(
        "You are in a group huddle with {}. You hear everyone's microphones mixed, and you are told who is speaking whenever that changes. Speak only when someone calls you by name or plainly speaks to you; otherwise stay silent and keep listening. Each ask you hand on names who asked.",
        here.join(", ")
    ))
}

fn thinking(content: &str) -> String {
    json!({ "type": "session.thinking.append", "delegation_id": Value::Null, "content": content })
        .to_string()
}

pub fn root_post(session: &str, me: u64, agent: u64) -> String {
    as_is!(
        "🎙️ Voice call `{session}`\n\nAnswer each ask in this thread: your first paragraph is spoken in the call, so keep it short; the rest stays here. If they ask you to go and do something and call them back, answer, then close the call (speech `Close {{ session: \"{session}\" }}`) and ring them back (speech `Ring` with to {me} and room \"{room}\") once it is done.",
        session = session,
        me = me,
        room = rooms_trait::direct::between(me, agent)
    )
}

pub fn ending_post(session: &str, reason: &str) -> String {
    let reason = view::design::clause(reason);
    as_is!(
        "**Voice call `{session}` ended:** {reason}.",
        session = session,
        reason = reason
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(speaker: &str, start_ms: u64, delta: &str) -> String {
        json!({ "type": format!("session.{speaker}_transcript.delta"), "start_ms": start_ms, "end_ms": start_ms + 100, "delta": delta }).to_string()
    }

    fn asked_agent(call_id: &str, arguments: Value) -> String {
        let item = json!({ "type": "function_call", "call_id": call_id, "name": "ask_agent", "arguments": arguments.to_string() });
        json!({ "type": "response.event", "delegation_id": "r1", "event": { "type": "response.output_item.done", "item": item } }).to_string()
    }

    #[test]
    fn a_function_of_the_setup_is_the_voices_own_ask_answered_at_once_and_spoken_on_no_delegation()
    {
        let mut talk = Talk::default();
        talk.heard(&said("input", 0, "Did it ship? I need it for the demo."));
        let arguments = json!({ "question": " Has the release shipped? ", "intent": "They want to demo it today.", "opinion": "Check the nightly tag." });
        let Heard::Delegated(asked) = talk.heard(&asked_agent("c1", arguments)) else {
            panic!("an ask");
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
            .replied("m1", "It shipped.", "")
            .iter()
            .map(|event| serde_json::from_str(event).unwrap())
            .collect();
        assert_eq!(spoken.len(), 1);
        assert_eq!(spoken[0]["type"], "session.instructions.append");
        assert_eq!(spoken[0]["delegation_id"], Value::Null);
        assert!(
            spoken[0]["content"]
                .as_str()
                .unwrap()
                .ends_with("It shipped.")
        );
        assert!(
            TAKEN.contains("Never say that you are asking"),
            "the voice never narrates a handoff"
        );
    }

    #[test]
    fn a_hang_up_call_is_the_call_ending_and_no_ask() {
        let mut talk = Talk::default();
        let item = json!({ "type": "function_call", "call_id": "c2", "name": speech::HANG_UP, "arguments": "{}" });
        let done = json!({ "type": "response.event", "delegation_id": "r1", "event": { "type": "response.output_item.done", "item": item } });
        assert_eq!(talk.heard(&done.to_string()), Heard::HangUp);
        let started = json!({ "type": "response.event", "delegation_id": "r1", "event": { "type": "response.output_item.added", "item": item } });
        assert_eq!(talk.heard(&started.to_string()), Heard::Nothing);
        assert!(talk.open.is_empty());
    }

    #[test]
    fn an_ask_without_a_question_is_sent_back_and_posts_nothing() {
        let mut talk = Talk::default();
        let Heard::Reply(events) = talk.heard(&asked_agent("c2", json!({ "intent": "unclear" })))
        else {
            panic!("a call sent back");
        };
        let output: Value = serde_json::from_str(&events[0]).unwrap();
        assert_eq!(output["item"]["call_id"], "c2");
        let told = output["item"]["output"].as_str().unwrap();
        assert!(told.contains("Call ask_agent again"), "{told}");
        assert!(talk.open.is_empty());
        let other = json!({ "type": "response.event", "event": { "type": "response.output_text.delta", "delta": "hi" } });
        assert_eq!(talk.heard(&other.to_string()), Heard::Nothing);
    }

    #[test]
    fn the_timeline_joins_a_speakers_fragments_and_places_each_step_in_order() {
        let mut talk = Talk::for_call(Voices {
            person: vec![15],
            model: vec![7],
            in_room: false,
        });
        talk.heard(&said("input", 0, "Did it"));
        talk.heard(&said("input", 200, " ship?"));
        talk.heard(&asked_agent("c1", json!({ "question": "Did it ship?" })));
        talk.heard(&said("output", 500, "Asking."));
        talk.replied("p1", "It shipped.", "Details here.");
        talk.heard(r#"{"type":"error","error":{"message":"bad event"}}"#);
        let moments: Vec<String> = talk
            .timeline()
            .into_iter()
            .map(|moment| match moment {
                Moment::Said(line) => format!("{} {:?} {}", line.start_ms, line.who, line.text),
                Moment::Step(at, row) => format!("{} step {at} {:?}", row.at_ms, row.step),
            })
            .collect();
        assert_eq!(
            moments,
            vec![
                "0 [15] Did it ship?".to_owned(),
                format!(
                    "300 step 0 {:?}",
                    Step::Asked {
                        delegation: "c1".into(),
                        ask: "Did it ship?".into()
                    }
                ),
                "500 [7] Asking.".to_owned(),
                format!(
                    "600 step 1 {:?}",
                    Step::Answered {
                        first: "It shipped.".into(),
                        rest: "Details here.".into()
                    }
                ),
                format!(
                    "600 step 2 {:?}",
                    Step::Problem {
                        what: "Voice model".into(),
                        sentence: "bad event".into()
                    }
                ),
            ]
        );
    }

    #[test]
    fn in_a_room_each_fragment_is_named_by_who_was_speaking_at_its_start() {
        let mut talk = Talk::for_call(Voices {
            person: vec![15],
            model: vec![7],
            in_room: true,
        });
        talk.cue(0, vec![15]);
        talk.cue(900, Vec::new());
        talk.cue(1000, vec![18]);
        talk.cue(1500, vec![15, 18]);
        talk.heard(&said("input", 100, "고"));
        talk.heard(&said("output", 300, "응"));
        talk.heard(&said("input", 950, "아직"));
        talk.heard(&said("input", 1100, "저요"));
        talk.heard(&said("input", 1600, "둘다"));
        let who: Vec<Vec<u64>> = talk.fragments.iter().map(|said| said.who.clone()).collect();
        assert_eq!(
            who,
            vec![vec![15], vec![7], vec![15], vec![18], vec![15, 18]],
            "a silent cue keeps the last people heard"
        );
    }

    fn spoken_words(events: Vec<String>) -> Vec<String> {
        events
            .iter()
            .map(|event| {
                let event: Value = serde_json::from_str(event).unwrap();
                assert_eq!(event["type"], "session.instructions.append");
                let content = event["content"].as_str().unwrap();
                content.strip_prefix(SAY_EXACTLY).unwrap().to_owned()
            })
            .collect()
    }

    fn drafted(talk: &mut Talk, message: &str, draft: &str) -> Vec<String> {
        spoken_words(talk.drafted(message, draft).unwrap_or_default())
    }

    #[test]
    fn the_voice_speaks_until_the_call_is_heard_to_have_got_past_its_words() {
        let mut talk = Talk::default();
        assert!(!talk.voice_speaks());
        talk.heard(&said("output", 1000, "Two things."));
        assert!(talk.voice_speaks());
        talk.heard(r#"{"type":"session.usage.updated","usage":{"seconds":1.05}}"#);
        assert!(talk.voice_speaks(), "billed only into the words");
        talk.heard(r#"{"type":"session.usage.updated","usage":{"seconds":2}}"#);
        assert!(!talk.voice_speaks(), "billed past them");
        talk.heard(&said("output", 3000, "By tonight."));
        talk.heard(&said("input", 3400, "Thanks"));
        assert!(!talk.voice_speaks(), "a person speaks after them");
        talk.heard(&said("output", 4000, "Sure."));
        talk.cue(4300, Vec::new());
        assert!(!talk.voice_speaks(), "the room is past them");
    }

    #[test]
    fn a_draft_is_spoken_a_finished_sentence_at_a_time_and_the_post_adds_only_the_rest() {
        let mut talk = Talk::default();
        talk.heard(&asked_agent("c1", json!({ "question": "Did it ship?" })));
        assert!(
            drafted(&mut talk, "p1", "It ship").is_empty(),
            "no sentence finished yet"
        );
        assert_eq!(
            drafted(&mut talk, "p1", "It shipped. Chan"),
            vec!["It shipped."]
        );
        assert!(
            drafted(&mut talk, "p1", "It shipped. Chan").is_empty(),
            "spoken once"
        );
        assert!(
            drafted(&mut talk, "p1", "It shipped.").is_empty(),
            "an older read says nothing"
        );
        assert_eq!(
            drafted(
                &mut talk,
                "p1",
                "It shipped. Change 821 is live.\n\nDetails"
            ),
            vec!["Change 821 is live."]
        );
        assert!(
            talk.replied("p1", "It shipped. Change 821 is live.", "Details")
                .is_empty()
        );
        assert!(
            drafted(
                &mut talk,
                "p1",
                "It shipped. Change 821 is live.\n\nDetails"
            )
            .is_empty()
        );
        talk.heard(&asked_agent("c2", json!({ "question": "When?" })));
        assert_eq!(
            drafted(&mut talk, "p2", "This morning. At "),
            vec!["This morning."]
        );
        assert_eq!(
            spoken_words(talk.replied("p2", "This morning. At nine", "")),
            vec!["At nine"]
        );
    }

    #[test]
    fn each_answer_is_spoken_whole_though_it_opens_as_the_one_before_did() {
        let mut talk = Talk::default();
        talk.heard(&asked_agent("c1", json!({ "question": "Is it merged?" })));
        assert_eq!(drafted(&mut talk, "p1", "Yes. "), vec!["Yes."]);
        assert!(
            talk.replied("p1", "Yes.", "").is_empty(),
            "spoken as it was drafted"
        );
        talk.heard(&asked_agent("c2", json!({ "question": "Is it on dev?" })));
        assert_eq!(drafted(&mut talk, "p2", "Yes. It"), vec!["Yes."]);
        assert_eq!(
            spoken_words(talk.replied("p2", "Yes. It's on dev.", "")),
            vec!["It's on dev."]
        );
        talk.heard(&asked_agent("c3", json!({ "question": "Is it live?" })));
        assert_eq!(
            spoken_words(talk.replied("p3", "Yes.", "")),
            vec!["Yes."],
            "a reply no draft spoke is spoken whole"
        );
    }

    #[test]
    fn a_spoken_draft_that_never_posts_leaves_a_problem_and_a_new_post_starts_over() {
        let mut talk = Talk::default();
        let nothing_asked = talk.drafted("p0", "Hello. ");
        assert_eq!(nothing_asked, None);
        talk.heard(&asked_agent("c1", json!({ "question": "Did it ship?" })));
        assert_eq!(drafted(&mut talk, "p1", "Yes. And"), vec!["Yes."]);
        assert!(!talk.awaits("p2"), "one post is spoken until it is over");
        assert_eq!(talk.drafted("p2", "No. And"), None);
        talk.dropped("p1", "the answer broke off");
        assert!(matches!(
            &talk.rows.last().unwrap().step,
            Step::Problem { what, .. } if what == "Agent"
        ));
        assert_eq!(talk.drafted("p1", "Yes. And so. "), None, "it is over");
        assert_eq!(
            drafted(&mut talk, "p2", "Yes. And"),
            vec!["Yes."],
            "a new post is spoken anew"
        );
        talk.over("p2");
        assert!(drafted(&mut talk, "p3", "No").is_empty());
        let rows = talk.rows.len();
        talk.dropped("p3", "the answer broke off");
        assert_eq!(talk.rows.len(), rows, "nothing of p3 was spoken");
    }

    #[test]
    fn a_reply_of_another_post_leaves_the_one_being_spoken_where_it_was() {
        let mut talk = Talk::default();
        talk.heard(&asked_agent("c1", json!({ "question": "Did it ship?" })));
        assert_eq!(drafted(&mut talk, "p2", "One. Tw"), vec!["One."]);
        assert_eq!(
            spoken_words(talk.replied("p1", "It shipped.", "")),
            vec!["It shipped."]
        );
        talk.heard(&asked_agent("c2", json!({ "question": "When?" })));
        assert_eq!(drafted(&mut talk, "p2", "One. Two. "), vec!["Two."]);
    }

    #[test]
    fn a_reply_speaks_its_first_paragraph_once_and_answers_every_open_ask() {
        let mut talk = Talk::default();
        talk.heard(&asked_agent("c1", json!({ "question": "Did it ship?" })));
        talk.heard(&asked_agent("c2", json!({ "question": "When?" })));
        let events = talk.replied("p1", "It shipped this morning.", "Change 821.");
        let events: Vec<Value> = events
            .iter()
            .map(|event| serde_json::from_str(event).unwrap())
            .collect();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["type"], "session.instructions.append");
        assert_eq!(events[0]["delegation_id"], Value::Null);
        assert_eq!(
            events[0]["content"],
            format!("{SAY_EXACTLY}It shipped this morning.")
        );
        assert!(talk.open.is_empty());
        assert!(talk.replied("p2", "late", "").is_empty());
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
        let root = root_post("18.ab12", 18, 17);
        assert!(
            root.starts_with("🎙️ Voice call `18.ab12`\n\nAnswer each ask in this thread"),
            "{root}"
        );
        assert!(root.contains("Close { session: \"18.ab12\" }"), "{root}");
        assert!(
            root.contains("`Ring` with to 18 and room \"dm-17-18\""),
            "a call answered from there finds the agent: {root}"
        );
        assert_eq!(
            ending_post("18.ab12", "hung up"),
            "**Voice call `18.ab12` ended:** hung up."
        );
        assert_eq!(
            ending_post("18.ab12", "The node went away."),
            "**Voice call `18.ab12` ended:** The node went away.",
            "one stop"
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
                by: vec!["ada (7)".into()],
                here: vec!["ada (7)".into(), "ben (8)".into()],
            }),
        };
        assert_eq!(
            post(&delegation, "18.ab12"),
            "**Voice ask** (call `18.ab12`): Check the release.\n\n**Asked by:** ada (7)\n\n**In the huddle:** ada (7), ben (8)"
        );
        let one: Value = serde_json::from_str(&speakers_cue(&["ada (7)".into()])).unwrap();
        assert_eq!(one["type"], "session.thinking.append");
        assert_eq!(one["content"], "Speaking now: ada (7).");
        let two = speakers_cue(&["ada (7)".into(), "ben (8)".into()]);
        let two: Value = serde_json::from_str(&two).unwrap();
        assert_eq!(two["content"], "Speaking at once: ada (7), ben (8).");
        let told: Value = serde_json::from_str(&huddle_cue(&["ada (7)".into()])).unwrap();
        assert!(
            told["content"]
                .as_str()
                .unwrap()
                .contains("Speak only when someone calls you by name")
        );
    }
}
