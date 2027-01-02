//! What a conversation's record tells, in order: what was said to its agent, what that said and where,
//! what reached it that nobody said, and the steps it took between, its thoughts and each call it made,
//! a gather's by themselves. A frame that says how a call ended tells nothing of its own where that call
//! stands beside it (`Entry::Ended`).
use abi::open::Open;
use harness_contract::gathered::{GATHER, calls_of};
use harness_contract::{
    Body, CallSaid, Frame, GistPart, GistTold, HarnessNotice, HeardWhy, Moment, Place, Principal,
    Said, Spot, ToolKind,
};
use model_wire::OwnStep;
use serde_json::Value;
use view::renamed::Renames;

use crate::news::News;
use crate::spoken::Words;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Call {
    pub part: GistPart,
    pub is_gathered: bool,
    /// This call tried to answer somebody but never reached them.
    pub is_unsent: bool,
    pub tool: String,
    pub doing: String,
    pub kind: Option<ToolKind>,
    pub took: Option<String>,
    pub answered: Option<String>,
    pub why: Option<String>,
    /// A step the agent took by itself, with its title as it reads beside the kind.
    pub own: Option<OwnStep>,
}

/// Something said to the agent, by whom and where. `answered_at` is where a post answers it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Heard {
    pub by: Option<u64>,
    pub name: Option<String>,
    pub at: Option<Spot>,
    pub words: Words,
    pub delivery: Option<Box<harness_contract::HeardAs>>,
    pub answered_at: Vec<Place>,
}

impl Heard {
    pub(crate) fn owed(&self) -> Option<u64> {
        self.delivery.as_ref()?.owed
    }

    pub(crate) fn is_a_notice(&self) -> bool {
        self.delivery
            .as_ref()
            .is_some_and(|heard| heard.why == HeardWhy::Notice)
    }

    /// Where a notice names the program that owns its place, it speaks as that program. A place keeps
    /// the id the program ran under when it was written, so both are read by the id it runs under now.
    pub(crate) fn program<'a>(&'a self, renames: &'a Renames) -> Option<&'a str> {
        let name = self.name.as_deref().filter(|_| self.is_a_notice())?;
        let name = renames.now(name);
        let of = renames.now(&self.at.as_ref()?.resource.program);
        (name == of).then_some(name)
    }
}

/// Something the agent said where others read it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Posted {
    pub at: Option<Place>,
    pub linked: Vec<Place>,
    pub with: harness_contract::PostedWith,
    pub words: Words,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Entry {
    Heard(Heard),
    Posted(Posted),
    /// It reacted with this emoji, or, with none, marked what it heard answered.
    Nodded(Option<String>),
    /// What it ended its turn on, which nobody was sent.
    Wrote(Words),
    News(News),
    /// What it thought, or wrote beside its calls, which nobody was sent either.
    Thought(Words),
    /// The rules or the tools it works by were told to it anew.
    Guided(News),
    Called(Call),
    /// How a call ended that was made before what is drawn here.
    Ended(CameBack),
}

/// Which part of what a frame tells stands in one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Share {
    All,
    /// The steps before what the frame is a moment for.
    Before,
    /// The steps after it.
    After,
}

impl Entry {
    /// The links in what it says, and the one it leads to.
    pub(crate) fn links(&self) -> impl Iterator<Item = &String> {
        let (words, link) = match self {
            Entry::Heard(heard) => (Some(&heard.words), None),
            Entry::Posted(posted) => (Some(&posted.words), None),
            Entry::Wrote(words) | Entry::Thought(words) => (Some(words), None),
            Entry::News(news) | Entry::Guided(news) => (news.words.as_ref(), news.link.as_ref()),
            Entry::Nodded(_) | Entry::Called(_) | Entry::Ended(_) => (None, None),
        };
        words
            .into_iter()
            .flat_map(|words| words.bare.iter())
            .chain(link)
    }

    pub(crate) fn is_a_step(&self) -> bool {
        match self {
            Entry::Thought(_) | Entry::Guided(_) | Entry::Called(_) | Entry::Ended(_) => true,
            Entry::Heard(_)
            | Entry::Posted(_)
            | Entry::Nodded(_)
            | Entry::Wrote(_)
            | Entry::News(_) => false,
        }
    }
}

/// The entries of a frame that stand in `share` of it, each with its place among all of them. What it
/// thought is counted with what it did before, wherever in the reply it thought it. Work splits at
/// the first attempt to answer, even if only the second reached somebody. Closing words follow
/// all the provider's steps, wherever it wrote them.
pub(crate) fn shared(entries: &[Entry], share: Share) -> impl Iterator<Item = (usize, &Entry)> {
    let first_told = entries.iter().position(|entry| match entry {
        Entry::Posted(_) | Entry::Nodded(_) => true,
        Entry::Called(call) => call.is_unsent,
        _ => false,
    });
    let is_before = move |at: usize, entry: &Entry| {
        matches!(entry, Entry::Thought(_)) || first_told.is_none_or(|told| at < told)
    };
    let every = entries.iter().enumerate();
    every.filter(move |(at, entry)| match share {
        Share::All => true,
        Share::Before => entry.is_a_step() && is_before(*at, entry),
        Share::After => entry.is_a_step() && !is_before(*at, entry),
    })
}

/// The end of a call: when that was, and what of it went wrong, with why.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CameBack {
    pub call: String,
    /// What it was, in its tool's words.
    pub about: String,
    pub time: u64,
    /// All of it, or the parts of a gather by their number.
    went_wrong: Vec<(Option<u32>, String)>,
}

impl CameBack {
    pub(crate) fn of(frame: &Frame, told: &[GistTold]) -> Option<CameBack> {
        let ended = |call: &str, about: String, went_wrong| CameBack {
            call: call.to_owned(),
            about,
            time: frame.time,
            went_wrong,
        };
        let Body::Harness { notice } = &frame.body else {
            let (call, tool, text) = answer(&frame.body)?;
            let goes_on = is_streaming(text);
            return (!goes_on).then(|| ended(call, named(tool), went_wrong(told, text)));
        };
        let HarnessNotice::Call {
            call, about, said, ..
        } = notice
        else {
            return None;
        };
        let text = said_at_its_end(said)?;
        let went_wrong = match said {
            CallSaid::Ended { .. } => went_wrong(told, text),
            _ => vec![(None, text.to_owned())],
        };
        Some(ended(call, about.clone(), went_wrong))
    }

    /// Why this part of it went wrong, none where it did not.
    pub(crate) fn why(&self, nth: u32) -> Option<&String> {
        let mut went_wrong = self.went_wrong.iter();
        let its = went_wrong.find(|(part, _)| part.is_none_or(|part| part == nth));
        its.map(|(_, why)| why)
    }

    pub(crate) fn why_any(&self) -> Option<&String> {
        self.went_wrong.first().map(|(_, why)| why)
    }
}

/// The call a frame answers, its tool and the words it answered with, none where they lie elsewhere.
fn answer(body: &Body) -> Option<(&str, &str, &str)> {
    match body {
        Body::Result {
            call, tool, text, ..
        }
        | Body::Arrived {
            call, tool, text, ..
        }
        | Body::Refused {
            call,
            tool,
            problem: text,
        } => Some((call, tool, text)),
        Body::Read { call, tool, .. } => Some((call, tool, "")),
        _ => None,
    }
}

/// Whether an answer says only that the call goes on, and its end comes later.
pub(crate) fn is_streaming(answer: &str) -> bool {
    let answer: Value = serde_json::from_str(answer).unwrap_or_default();
    answer["streaming"] == true
}

/// What a stream said as it ended, none where the call goes on.
pub(crate) fn said_at_its_end(said: &CallSaid) -> Option<&str> {
    Some(match said {
        CallSaid::Notes { .. } | CallSaid::Replaced => return None,
        CallSaid::Ended { said } => said,
        CallSaid::NotStarted { why } | CallSaid::BrokeOff { why, .. } => why,
        CallSaid::EndedUnsaid { body, .. } => body,
        CallSaid::NotHttp { fault } => fault,
        CallSaid::ClosedEarly { .. } | CallSaid::Cut { .. } | CallSaid::Missed { .. } => "",
    })
}

fn went_wrong(told: &[GistTold], text: &str) -> Vec<(Option<u32>, String)> {
    let mut failures = std::collections::BTreeMap::new();
    for one in told {
        match one {
            GistTold::CameBack { ended_badly, .. } => {
                for (nth, why) in &ended_badly.0 {
                    failures.insert(Some(*nth), why.clone());
                }
            }
            GistTold::Refused { parts, .. } if parts.is_empty() => {
                failures.insert(None, text.to_owned());
            }
            GistTold::Refused { parts, .. } => {
                let answer: Value = serde_json::from_str(text).unwrap_or_default();
                for &nth in parts {
                    failures.entry(Some(nth)).or_insert_with(|| {
                        answer["results"][nth as usize]["text"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned()
                    });
                }
            }
            _ => {}
        }
    }
    failures.into_iter().collect()
}

impl Call {
    pub(crate) fn place(&self) -> (String, u32) {
        (self.part.call.clone(), self.part.nth)
    }

    pub(crate) fn is_hidden(&self) -> bool {
        self.own.as_ref().is_some_and(|step| step.hidden)
    }

    pub(crate) fn line(&self) -> String {
        if let Some(own) = &self.own {
            return match own.hidden {
                true => say!(what_it_held_is_hidden).to_owned(),
                false => own.title.clone(),
            };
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
        _ => None,
    });
    its.unwrap_or_else(|| (named(tool), None))
}

fn call(tool: &str, part: GistPart, took: String, told: &[GistTold]) -> Call {
    let (doing, kind) = does(tool, &part, told);
    let is_unsent = told
        .iter()
        .any(|one| matches!(one, GistTold::Unsent { part: of } if *of == part));
    Call {
        is_unsent,
        part,
        is_gathered: false,
        tool: tool.to_owned(),
        doing,
        kind,
        took: Some(took),
        answered: None,
        why: None,
        own: None,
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
        "write_todos" | "write todos" => say!(step_updates_todos),
        "other" => say!(step_of_another_kind),
        _ => return None,
    })
}

/// One letter in escaped UTF-8. Leave separators, controls and incomplete escapes as written.
fn letter(mut rest: &str) -> Option<(char, usize)> {
    let mut bytes = [0; 4];
    for n in 1..=bytes.len() {
        let pair = rest.strip_prefix('%')?.get(..2)?;
        bytes[n - 1] = u8::from_str_radix(pair, 16).ok()?;
        rest = &rest[3..];
        if let Ok(text) = str::from_utf8(&bytes[..n]) {
            let ch = text.chars().next()?;
            return (ch.is_alphanumeric() || ch == ' ').then_some((ch, n * 3));
        }
    }
    None
}

fn page_title(mut rest: &str) -> String {
    let mut title = String::with_capacity(rest.len());
    while let Some(at) = rest.find('%') {
        title.push_str(&rest[..at]);
        rest = &rest[at..];
        let (ch, len) = letter(rest).unwrap_or(('%', 1));
        title.push(ch);
        rest = &rest[len..];
    }
    title.push_str(rest);
    title
}

pub(crate) fn described_step(kind: &str, took: &str) -> Option<(&'static str, OwnStep)> {
    let mut own = serde_json::from_str::<OwnStep>(took).ok()?;
    let kind = match (own.hidden, kind, own.title.as_str()) {
        (false, "other" | "write_todos", "write_todos") => {
            own.title.clear();
            "write_todos"
        }
        (false, "fetch", title) => {
            own.title = page_title(title);
            kind
        }
        _ => kind,
    };
    let words = step_words(kind).unwrap_or_else(|| say!(step_of_another_kind));
    Some((words, own))
}

fn own_step(id: &str, name: &str, took: &str, told: &[GistTold]) -> Vec<Entry> {
    let Some((does, own)) = described_step(name, took) else {
        return calls(id, name, took, told);
    };
    let part = GistPart {
        call: id.to_owned(),
        nth: 0,
    };
    vec![Entry::Called(Call {
        doing: does.to_owned(),
        own: Some(own),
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
    let each = calls_of(&gathered)
        .enumerate()
        .map(|(nth, (tool, input))| Call {
            is_gathered: true,
            ..call(tool, part(nth), input.to_string(), told)
        });
    let each: Vec<Call> = each.collect();
    let each = match each.is_empty() {
        true => vec![call(tool, part(0), took.to_owned(), told)],
        false => each,
    };
    let each = each.into_iter();
    let each = each.map(|call| said_by(&call.part, told).unwrap_or(Entry::Called(call)));
    each.collect()
}

/// What a call said, where that is told and not the call.
fn said_by(part: &GistPart, told: &[GistTold]) -> Option<Entry> {
    told.iter().find_map(|told| match told {
        GistTold::Posted { part: of, .. } | GistTold::Nodded { part: of, .. } if of == part => {
            of_what_is_told(told)
        }
        _ => None,
    })
}

fn with_sources(text: &str, from: &[String]) -> Words {
    if from.is_empty() {
        return Words::of(text);
    }
    Words::of(&say!(text_sources_from, text, from = from.join(", ")))
}

/// A provider breaks what its model wrote wherever it cites something: the pieces read as one, with
/// what they cite after them.
#[derive(Default)]
struct Wrote<'a> {
    text: String,
    cited: Vec<&'a String>,
}

impl Wrote<'_> {
    fn words(&mut self) -> Option<Words> {
        let Wrote { text, cited } = std::mem::take(self);
        (!text.trim().is_empty()).then(|| with_sources(&text, &harness_contract::sources(cited)))
    }
}

fn turned(said: &[Said], told: &[GistTold]) -> Vec<Entry> {
    let ends_on_words = |told: &GistTold| matches!(told, GistTold::Ended { text: Some(_), .. });
    let wrote_as = match told.iter().any(ends_on_words) {
        true => Entry::Wrote,
        false => Entry::Thought,
    };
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
                wrote.cited.extend(citations);
                continue;
            }
            _ => entries.extend(wrote.words().map(wrote_as)),
        }
        match said {
            Said::Thinking { text, .. } if !text.trim().is_empty() => {
                entries.push(Entry::Thought(Words::of_a_thought(text)));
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
    entries.extend(wrote.words().map(wrote_as));
    entries
}

fn account(principal: &Principal) -> Option<u64> {
    match principal {
        Principal::Account(account) => Some(*account),
        Principal::Root => None,
    }
}

/// Something that waits to be told to an agent: by whom, the name they are told by, and the words.
pub(crate) struct Waiting {
    pub by: Option<u64>,
    pub name: Option<String>,
    pub text: String,
}

pub(crate) fn waiting(body: &Body) -> Vec<Waiting> {
    match body {
        Body::Heard { items } => {
            let waiting = items.iter().map(|item| Waiting {
                by: account(&item.envelope.author),
                name: Some(item.envelope.name.clone()),
                text: item.envelope.text.clone(),
            });
            waiting.collect()
        }
        #[allow(deprecated)]
        Body::Post { author, text } | Body::Light { author, text } => vec![Waiting {
            by: account(author),
            name: None,
            text: text.clone(),
        }],
        body => vec![Waiting {
            by: None,
            name: None,
            text: body.text(),
        }],
    }
}

/// None of what is told as work.
fn of_what_is_told(told: &GistTold) -> Option<Entry> {
    Some(match told {
        GistTold::Asked(asked) => {
            let mut delivery = asked.heard.0.clone();
            let quoted = delivery.as_mut().and_then(|heard| heard.names.take());
            let quoted = quoted.filter(|q| !q.text.is_empty());
            let words = match quoted {
                Some(named) => {
                    let quote = named.text.replace('\n', "\n> ");
                    Words::of(&format!("> {} · {quote}\n\n{}", named.name, asked.text))
                }
                None => Words::of(&asked.text),
            };
            Entry::Heard(Heard {
                by: account(&asked.by),
                name: asked.name.clone(),
                at: asked.at.clone(),
                words,
                delivery,
                answered_at: asked.answered_at.clone(),
            })
        }
        GistTold::Posted {
            at,
            linked,
            text,
            with,
            ..
        } => Entry::Posted(Posted {
            with: with.0.clone(),
            at: at.clone(),
            linked: linked.clone(),
            words: Words::of(text),
        }),
        GistTold::Nodded { emoji, .. } => Entry::Nodded(emoji.clone()),
        GistTold::Ended { text, sources } => Entry::Wrote(with_sources(text.as_ref()?, &sources.0)),
        GistTold::Noticed { notice } => Entry::News(News::of(notice)),
        GistTold::Noted { text } => Entry::News(News::noted(text)),
        GistTold::SummedUp => Entry::News(News::summed_up()),
        GistTold::Called { .. }
        | GistTold::Unsent { .. }
        | GistTold::CameBack { .. }
        | GistTold::Refused { .. } => {
            return None;
        }
    })
}

pub(crate) fn of_a_frame(frame: &Frame, told: &[GistTold]) -> Vec<Entry> {
    match &frame.body {
        Body::Turn { said, .. } => turned(said, told),
        Body::Harness { notice } if notice.guides() => vec![Entry::Guided(News::of(notice))],
        _ => {
            let entries = told.iter().filter_map(of_what_is_told);
            let mut entries: Vec<Entry> = entries.collect();
            if entries.is_empty() {
                entries.extend(CameBack::of(frame, told).map(Entry::Ended));
            }
            entries
        }
    }
}

pub(crate) fn of_a_moment(moment: &Moment) -> Vec<Entry> {
    let refused = moment.refused.iter().map(|refused| {
        Entry::Called(Call {
            part: refused.part.clone(),
            is_unsent: false,
            is_gathered: false,
            tool: refused.tool.clone(),
            doing: refused.doing.clone(),
            kind: refused.kind,
            took: None,
            answered: None,
            why: Some(refused.why.clone()),
            own: None,
        })
    });
    let told = moment.told.iter().filter_map(Open::read);
    let told = told.filter_map(|told| of_what_is_told(&told));
    told.chain(refused).collect()
}
