//! What a call heard and owes: each transcript fragment both ways, each delegation the voice model
//! made with its ask cut from the person's words before it, and the agent's replies that answer them.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const RECENT_TURNS: usize = 4;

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

/// A piece of work the voice model handed to the agent, with the ask its transcript holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delegation {
    pub id: String,
    pub ask: String,
    pub recent: Vec<(Speaker, String)>,
}

/// What one data-channel event means to the call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    Nothing,
    Delegated(Delegation),
    Closed(String),
    Refused(String),
}

/// The call's words and open work.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Talk {
    pub fragments: Vec<Fragment>,
    cut: usize,
    pub open: Vec<Delegation>,
}

impl Talk {
    pub fn heard(&mut self, event: &str) -> Heard {
        let Ok(event) = serde_json::from_str::<Value>(event) else {
            return Heard::Nothing;
        };
        match event["type"].as_str() {
            Some("session.input_transcript.delta") => self.said(Speaker::Person, &event),
            Some("session.output_transcript.delta") => self.said(Speaker::Model, &event),
            Some("session.delegation.created") => self.delegated(&event),
            Some("session.closed") => {
                let reason = event["reason"].as_str().unwrap_or("closed");
                Heard::Closed(reason.to_owned())
            }
            Some("error") => {
                let message = event["error"]["message"].as_str();
                Heard::Refused(message.unwrap_or("the voice model refused").to_owned())
            }
            _ => Heard::Nothing,
        }
    }

    fn said(&mut self, speaker: Speaker, event: &Value) -> Heard {
        let text = event["delta"].as_str().unwrap_or_default();
        if !text.is_empty() {
            self.fragments.push(Fragment {
                speaker,
                start_ms: event["start_ms"].as_u64().unwrap_or_default(),
                text: text.to_owned(),
            });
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
        let recent = turns(&self.fragments[..self.cut]);
        let recent = recent[recent.len().saturating_sub(RECENT_TURNS)..].to_vec();
        self.cut += before;
        let delegation = Delegation {
            id: id.to_owned(),
            ask,
            recent,
        };
        self.open.push(delegation.clone());
        Heard::Delegated(delegation)
    }

    pub fn replied(&mut self, reply: &str) -> Vec<String> {
        let spoken = first_paragraph(reply);
        let answered = std::mem::take(&mut self.open);
        let Some((newest, older)) = answered.split_last() else {
            return Vec::new();
        };
        let mut events: Vec<String> = older
            .iter()
            .map(|delegation| {
                json!({
                    "type": "session.thinking.append",
                    "delegation_id": delegation.id,
                    "content": spoken,
                })
                .to_string()
            })
            .collect();
        let speak = json!({
            "type": "session.commentary.append",
            "delegation_id": newest.id,
            "content": spoken,
        });
        events.push(speak.to_string());
        events
    }

    pub fn turns(&self) -> Vec<(Speaker, String)> {
        turns(&self.fragments)
    }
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

pub fn first_paragraph(text: &str) -> String {
    text.trim()
        .split("\n\n")
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

pub fn post(delegation: &Delegation, session: &str) -> String {
    let mut text = format!("**Voice ask** (call `{session}`): {}\n", delegation.ask);
    for (speaker, said) in &delegation.recent {
        let who = match speaker {
            Speaker::Person => "Them",
            Speaker::Model => "Voice",
        };
        text.push_str(&format!("> {who}: {said}\n"));
    }
    text.push_str(&format!(
        "\nAnswer in this thread: your first paragraph is spoken in the call, so keep it short; the rest stays here. If they asked you to hang up, answer, then close the call (voice `Close {{ session: \"{session}\" }}`), and ring them back (voice `Ring`) once it is done."
    ));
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
        let Heard::Delegated(second) = talk.heard(&delegated("d2", 4500)) else {
            panic!("a client delegation");
        };
        assert_eq!(second.ask, "No, Thursday.");
        assert_eq!(
            second.recent.last(),
            Some(&(
                Speaker::Person,
                "Check the release and call me back.".to_owned()
            ))
        );
    }

    #[test]
    fn a_reply_speaks_its_first_paragraph_for_the_newest_delegation_and_closes_the_older() {
        let mut talk = Talk::default();
        talk.heard(&delegated("d1", 0));
        talk.heard(&delegated("d2", 0));
        let events = talk.replied("It shipped this morning.\n\nDetails: change 821, block 761900.");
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
        assert!(talk.replied("late").is_empty());
    }

    #[test]
    fn delegations_to_other_targets_and_unknown_events_are_nothing_to_the_call() {
        let mut talk = Talk::default();
        let responses = json!({ "type": "session.delegation.created", "offset_ms": 0, "delegation": { "id": "r", "type": "delegation", "target": "responses" } });
        assert_eq!(talk.heard(&responses.to_string()), Heard::Nothing);
        assert_eq!(talk.heard("not json"), Heard::Nothing);
        assert_eq!(
            talk.heard(r#"{"type":"session.closed","reason":"expired"}"#),
            Heard::Closed("expired".into())
        );
    }

    #[test]
    fn the_post_names_the_call_and_asks_for_a_short_spoken_first_paragraph() {
        let delegation = Delegation {
            id: "d1".into(),
            ask: "Check the release.".into(),
            recent: vec![(Speaker::Model, "Sure.".into())],
        };
        let text = post(&delegation, "18.ab12");
        assert!(text.starts_with("**Voice ask** (call `18.ab12`): Check the release."));
        assert!(text.contains("> Voice: Sure."));
        assert!(text.contains("Close { session: \"18.ab12\" }"));
    }
}
