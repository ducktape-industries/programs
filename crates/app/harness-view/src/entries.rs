//! What a conversation's record draws of one frame, in order: what was said to its agent, what that
//! wrote and thought, and each call it made with what it took, a gather's by themselves. A frame that
//! says how a call ended draws nothing: that stands in the call.
use abi::open::Open;
use harness_contract::gathered::{GATHER, calls_of};
use harness_contract::{Body, Frame, GistPart, GistTold, Moment, Place, Principal, Said, ToolKind};
use model_wire::OwnStep;
use serde_json::Value;

use crate::spoken::Words;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Call {
    pub part: GistPart,
    pub is_gathered: bool,
    pub tool: String,
    pub doing: String,
    pub kind: Option<ToolKind>,
    pub took: Option<String>,
    pub answered: Option<String>,
    pub why: Option<String>,
    /// What it held stayed on the computer its agent runs on.
    pub is_hidden: bool,
}

/// Whose words some are.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Voice {
    /// Said to the agent.
    Heard {
        by: Option<u64>,
        name: Option<String>,
        at: Option<resource_trait::Resource>,
    },
    /// Said by it somewhere.
    Posted {
        at: Option<Place>,
    },
    /// Said by it here alone.
    Wrote,
    Thought,
    /// What stands for all that was before it.
    Summed,
    /// Told by harness of the conversation itself.
    Noted,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Entry {
    Said(Voice, Words),
    Called(Call),
}

impl Entry {
    fn said(voice: Voice, text: &str) -> Entry {
        Entry::Said(voice, Words::of(text))
    }
}

impl Call {
    pub(crate) fn place(&self) -> (String, u32) {
        (self.part.call.clone(), self.part.nth)
    }

    pub(crate) fn line(&self) -> String {
        if self.is_hidden {
            return say!(what_it_held_is_hidden).to_owned();
        }
        let Some(took) = &self.took else {
            return String::new();
        };
        let said = match serde_json::from_str(took) {
            Ok(Value::Object(fields)) => {
                let each = fields.values().map(said).collect::<Vec<_>>();
                each.join(" ")
            }
            Ok(value) => said(&value),
            Err(_) => took.clone(),
        };
        said.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

pub(crate) fn said(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        value => value.to_string(),
    }
}

pub(crate) fn named(tool: &str) -> String {
    tool.replace('_', " ")
}

fn does(tool: &str, part: &GistPart, told: &[GistTold]) -> (String, Option<ToolKind>) {
    let its = told.iter().find_map(|told| match told {
        GistTold::Called {
            part: of,
            doing,
            kind,
        } if of == part => Some((doing.clone(), *kind)),
        GistTold::Posted { part: of, .. } if of == part => {
            Some((say!(posting_message).to_owned(), Some(ToolKind::Writes)))
        }
        _ => None,
    });
    its.unwrap_or_else(|| (named(tool), None))
}

fn call(tool: &str, part: GistPart, took: String, told: &[GistTold]) -> Call {
    let (doing, kind) = does(tool, &part, told);
    Call {
        part,
        is_gathered: false,
        tool: tool.to_owned(),
        doing,
        kind,
        took: Some(took),
        answered: None,
        why: None,
        is_hidden: false,
    }
}

pub(crate) fn step_words(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "read" => say!(step_reads),
        "edit" => say!(step_changes),
        "delete" => say!(step_deletes),
        "move" => say!(step_moves),
        "search" => say!(step_searches),
        "execute" => say!(step_runs_a_command),
        "think" => say!(step_thinks),
        "fetch" => say!(step_opens_a_page),
        "switch_mode" | "switch mode" => say!(step_switches_mode),
        "other" => say!(step_of_another_kind),
        _ => return None,
    })
}

pub(crate) fn described_step(kind: &str, took: &str) -> Option<(&'static str, bool)> {
    let own = serde_json::from_str::<OwnStep>(took).ok()?;
    let words = step_words(kind).unwrap_or_else(|| say!(step_of_another_kind));
    Some((words, own.hidden))
}

fn own_step(id: &str, name: &str, took: &str, told: &[GistTold]) -> Vec<Entry> {
    let Some((does, is_hidden)) = described_step(name, took) else {
        return calls(id, name, took, told);
    };
    let part = GistPart {
        call: id.to_owned(),
        nth: 0,
    };
    vec![Entry::Called(Call {
        doing: does.to_owned(),
        is_hidden,
        ..call(name, part, took.to_owned(), told)
    })]
}

fn calls(id: &str, tool: &str, took: &str, told: &[GistTold]) -> Vec<Entry> {
    let part = |nth: usize| GistPart {
        call: id.to_owned(),
        nth: nth as u32,
    };
    let gathered = (tool == GATHER).then(|| serde_json::from_str::<Value>(took).ok());
    let gathered = gathered.flatten().unwrap_or_default();
    let each = calls_of(&gathered).enumerate().map(|(nth, (tool, input))| {
        Entry::Called(Call {
            is_gathered: true,
            ..call(tool, part(nth), input.to_string(), told)
        })
    });
    let each: Vec<Entry> = each.collect();
    match each.is_empty() {
        true => vec![Entry::Called(call(tool, part(0), took.to_owned(), told))],
        false => each,
    }
}

fn sources(citations: &[String]) -> Vec<String> {
    let mut sources: Vec<String> = Vec::new();
    for citation in citations {
        let citation: Value = serde_json::from_str(citation).unwrap_or_default();
        let mut names = ["title", "document_title", "url"].iter();
        let named = names.find_map(|key| citation[*key].as_str().filter(|name| !name.is_empty()));
        if let Some(named) = named.filter(|named| !sources.iter().any(|source| source == named)) {
            sources.push(named.to_owned());
        }
    }
    sources
}

/// A provider breaks what its model wrote wherever it cites something: the pieces read as one, with
/// what they cite after them.
#[derive(Default)]
struct Wrote {
    text: String,
    cited: Vec<String>,
}

impl Wrote {
    fn entry(&mut self) -> Option<Entry> {
        let Wrote { text, cited } = std::mem::take(self);
        let from = sources(&cited);
        let text = match from.is_empty() {
            true => text,
            false => say!(text_sources_from, text, from = from.join(", ")),
        };
        (!text.trim().is_empty()).then(|| Entry::said(Voice::Wrote, &text))
    }
}

fn turned(said: &[Said], told: &[GistTold]) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut wrote = Wrote::default();
    for said in said {
        match said {
            Said::Text(text) => {
                wrote.text.push_str(text);
                continue;
            }
            Said::Cited { text, citations } => {
                wrote.text.push_str(text);
                wrote.cited.extend(citations.iter().cloned());
                continue;
            }
            _ => entries.extend(wrote.entry()),
        }
        match said {
            Said::Thinking { text, .. } if !text.trim().is_empty() => {
                entries.push(Entry::said(Voice::Thought, text));
            }
            Said::Text(_)
            | Said::Cited { .. }
            | Said::Thinking { .. }
            | Said::RedactedThinking(_) => {}
            Said::ToolUse { id, name, input } => entries.extend(calls(id, name, input, told)),
            Said::ServerToolUse { id, name, input } => {
                entries.extend(own_step(id, name, input, told));
            }
            Said::ServerToolResult(answered) => {
                if let Some(Entry::Called(call)) = entries.last_mut() {
                    call.answered = Some(answered.clone());
                }
            }
        }
    }
    entries.extend(wrote.entry());
    entries
}

fn account(principal: &Principal) -> Option<u64> {
    match principal {
        Principal::Account(account) => Some(*account),
        Principal::Root => None,
    }
}

/// Something said to an agent: by whom, the name they are told by, and the words.
pub(crate) struct Heard {
    pub by: Option<u64>,
    pub name: Option<String>,
    pub text: String,
}

pub(crate) fn heard(body: &Body) -> Vec<Heard> {
    match body {
        Body::Heard { items } => {
            let heard = items.iter().map(|item| Heard {
                by: account(&item.envelope.author),
                name: Some(item.envelope.name.clone()),
                text: item.envelope.text.clone(),
            });
            heard.collect()
        }
        #[allow(deprecated)]
        Body::Post { author, text } | Body::Light { author, text } => vec![Heard {
            by: account(author),
            name: None,
            text: text.clone(),
        }],
        body => vec![Heard {
            by: None,
            name: None,
            text: body.text(),
        }],
    }
}

pub(crate) fn of_a_frame(frame: &Frame, told: &[GistTold]) -> Vec<Entry> {
    let said = |by: Option<u64>, text: &str| {
        let (name, at) = (None, None);
        Entry::said(Voice::Heard { by, name, at }, text)
    };
    match &frame.body {
        Body::Heard { items } => {
            let heard = items.iter().map(|item| {
                let voice = Voice::Heard {
                    by: account(&item.envelope.author),
                    name: Some(item.envelope.name.clone()),
                    at: Some(item.envelope.place.resource.clone()),
                };
                Entry::said(voice, &item.envelope.text)
            });
            heard.collect()
        }
        #[allow(deprecated)]
        Body::Post { author, text } | Body::Light { author, text } => {
            vec![said(account(author), text)]
        }
        Body::Harness { .. } => vec![said(None, &frame.body.text())],
        Body::Turn { said, .. } => turned(said, told),
        Body::Compaction { .. } => vec![Entry::said(Voice::Summed, &frame.body.text())],
        Body::Notice { .. } => vec![Entry::said(Voice::Noted, &frame.body.text())],
        Body::Result { .. }
        | Body::Read { .. }
        | Body::Receipt { .. }
        | Body::Arrived { .. }
        | Body::Refused { .. } => Vec::new(),
    }
}

pub(crate) fn of_a_moment(moment: &Moment) -> Vec<Entry> {
    let refused = moment.refused.iter().map(|refused| {
        Entry::Called(Call {
            part: refused.part.clone(),
            is_gathered: false,
            tool: refused.tool.clone(),
            doing: refused.doing.clone(),
            kind: refused.kind,
            took: None,
            answered: None,
            why: Some(refused.why.clone()),
            is_hidden: false,
        })
    });
    let told = moment.told.iter().filter_map(Open::read);
    let said = told.filter_map(|told| match told {
        GistTold::Asked(asked) => {
            let voice = Voice::Heard {
                by: account(&asked.by),
                name: asked.name,
                at: asked.at.map(|spot| spot.resource),
            };
            Some(Entry::said(voice, &asked.text))
        }
        GistTold::Posted { at, text, .. } => Some(Entry::said(Voice::Posted { at }, &text)),
        GistTold::Ended { text } => Some(Entry::said(Voice::Wrote, &text?)),
        _ => None,
    });
    said.chain(refused).collect()
}
