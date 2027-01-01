//! What a request asks for, in its programs' own words: the host's describe of each op, else the
//! op's variant and arguments as the program's interface reads them. An op that has sent or put up a text
//! in its signer's name reads as its program words it beside that text (the `confirming` trait). A vote's op
//! is the op its role's program runs once the validators carry it.
use approvals_contract::Subject;
use confirming_trait::{Paper, Sending, Sheet, Words, in_language, sheet_in_language};
use futures::future::join_all;
use view::accounts::{Holder, Names, Principal, Read};
use view::methods::{Description, Field, ProgramDescribe, Value};
use view::prelude::*;
use view::sentence::spoken;

use crate::alike::{self, Group};
use crate::difference::inked;
use crate::items::untailed;
use crate::read::Source;
use crate::words;

/// Whether an op takes effect as the reader answers, or once others approved it too.
const HERE_AND_NOW: bool = false;
const ONCE_OTHERS_APPROVE: bool = true;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Asks {
    Decision(approvals_contract::Decision),
    One(Said),
    Several { ops: Vec<Said>, groups: Vec<Group> },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Said {
    Described(Told),
    Unread(Raw),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Raw {
    pub(crate) why: String,
    pub(crate) program: Option<String>,
    pub(crate) vote: Option<String>,
    pub(crate) payload: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Told {
    pub(crate) program: String,
    pub(crate) vote: Option<String>,
    pub(crate) title: String,
    pub(crate) facts: Vec<Fact>,
    pub(crate) in_full: Option<String>,
    pub(crate) decoded: Option<serde_json::Value>,
    pub(crate) sent: Option<Box<Sent>>,
}

/// What an op has sent or put up in its signer's name: what follows from that, and the text as whoever gets
/// it will see it, with what it takes the place of.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sent {
    pub(crate) follows: Vec<String>,
    pub(crate) label: String,
    pub(crate) paper: design::Paper,
    pub(crate) examples: Option<String>,
}

impl Sent {
    fn of(follows: Vec<String>, sheet: &Sheet) -> Sent {
        let before = sheet.instead_of.as_ref();
        let stood = |label: &str| {
            let heads = before.map(|before| before.heads.iter());
            let head = heads.and_then(|mut heads| heads.find(|head| head.label == label));
            head.map(|head| head.said.as_slice())
        };
        let Paper { heads, text } = &sheet.paper;
        let gone = before.into_iter().flat_map(|before| &before.heads);
        let gone = gone.filter(|head| heads.iter().all(|now| now.label != head.label));
        let heads = heads.iter().map(|head| {
            let before = before.map(|_| stood(&head.label).unwrap_or_default());
            (head.label.clone(), inked(before, &head.said))
        });
        let gone = gone.map(|head| (head.label.clone(), inked(Some(&head.said), &[])));
        Sent {
            follows,
            label: sheet.label.clone(),
            paper: design::Paper {
                heads: heads.chain(gone).collect(),
                text: inked(before.map(|before| before.text.as_slice()), text),
            },
            examples: sheet.examples.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fact {
    pub(crate) label: String,
    pub(crate) value: Value,
}

impl Fact {
    pub(crate) fn key(&self, names: &Names) -> Option<String> {
        let Value::Key(key) = &self.value else {
            return None;
        };
        let print = design::fingerprint(key);
        let Holder::Account(number) = names.holder(key) else {
            return Some(print);
        };
        let Read::Is(known) = names.read(number) else {
            return Some(print);
        };
        match known.kind() {
            Some(identity_role::Kind::Program {
                category: identity_role::Category::Computer,
                ..
            }) if !known.revoked() => Some(format!("{print} · {}", known.called())),
            _ => Some(print),
        }
    }

    pub(crate) fn summary(&self, names: &Names) -> String {
        self.key(names).unwrap_or_else(|| self.text(names))
    }

    pub(crate) fn text(&self, names: &Names) -> String {
        shown(&self.value, &|account| names.spoken(account))
    }

    /// As `text`, with nothing where an account's name is not read: what is looked for in a why.
    pub(crate) fn text_so_far(&self, names: &Names) -> String {
        shown(&self.value, &|account| names.member(account))
    }

    pub(crate) fn accounts(&self) -> Vec<u64> {
        accounts(&self.value)
    }

    pub(crate) fn link(&self, chain: Option<&str>) -> Option<String> {
        let Value::Item { program, path, .. } = &self.value else {
            return None;
        };
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(chain?, program, &path)
    }

    /// Whether a signer holds it against what another place shows, letter by letter: a key, a
    /// digest, bytes written whole.
    pub(crate) fn is_to_copy(&self) -> bool {
        match &self.value {
            Value::Key(_) | Value::Hash(_) => true,
            Value::Bytes { len, .. } => *len > 0 && !cut(&self.value),
            Value::Op { op, .. } => !op.is_empty() && !cut(&self.value),
            Value::Text(_)
            | Value::Account(_)
            | Value::Program(_)
            | Value::Amount { .. }
            | Value::Time(_)
            | Value::Item { .. }
            | Value::List(_) => false,
        }
    }
}

impl Asks {
    pub(crate) fn decision(&self) -> Option<&approvals_contract::Decision> {
        match self {
            Asks::Decision(d) => Some(d),
            _ => None,
        }
    }

    pub(crate) fn ops(&self) -> &[Said] {
        match self {
            Asks::Decision(_) => &[],
            Asks::One(said) => std::slice::from_ref(said),
            Asks::Several { ops, .. } => ops,
        }
    }

    pub(crate) fn told(&self) -> Option<&Told> {
        match self {
            Asks::One(said) => said.told(),
            Asks::Decision(_) | Asks::Several { .. } => None,
        }
    }

    pub(crate) fn is_read(&self) -> bool {
        let read = |said: &Said| matches!(said, Said::Described(_));
        self.ops().iter().all(read)
    }

    pub(crate) fn accounts(&self) -> Vec<u64> {
        self.ops().iter().flat_map(Said::accounts).collect()
    }

    pub(crate) const CARD_LINES: usize = 10;

    pub(crate) fn is_told_whole_in_a_card(&self, names: &Names) -> bool {
        let mut lines = self.ops().len();
        for op in self.ops() {
            match op {
                Said::Described(told) if told.fits_a_card(names) => lines += told.facts.len(),
                Said::Unread(raw) if raw.payload.is_empty() => {}
                _ => return false,
            }
        }
        lines <= Self::CARD_LINES
    }
}

impl Told {
    /// The same in its program's own words, beside the text it has sent. It is like no other op, since a row
    /// of several shows no text.
    fn that_sends(self, words: Words, sheet: &Sheet) -> Told {
        let said = words.facts.into_iter().map(|fact| Fact {
            label: fact.label,
            value: Value::Text(fact.value),
        });
        let own = self.facts.into_iter().filter(|_| !words.is_whole);
        Told {
            title: words.title,
            facts: said.chain(own).collect(),
            decoded: None,
            sent: Some(Box::new(Sent::of(words.follows, sheet))),
            ..self
        }
    }

    fn fits_a_card(&self, names: &Names) -> bool {
        let is_short_enough = self.in_full.is_none() && self.sent.is_none();
        let is_whole = is_short_enough && is_short(&self.title);
        is_whole
            && self
                .facts
                .iter()
                .all(|fact| is_short(&fact.label) && is_short(&fact.text(names)))
    }
}

/// One line no longer than a key or a digest in hex, the longest a description carries whole.
fn is_short(said: &str) -> bool {
    let no_longer_than_a_digest = said.chars().count() <= 2 * Value::WHOLE_BYTES;
    no_longer_than_a_digest && !said.contains(['\r', '\n'])
}

impl Said {
    pub(crate) fn told(&self) -> Option<&Told> {
        match self {
            Said::Described(told) => Some(told),
            Said::Unread(_) => None,
        }
    }

    pub(crate) fn accounts(&self) -> Vec<u64> {
        let facts = self.told().into_iter().flat_map(|told| &told.facts);
        facts.flat_map(Fact::accounts).collect()
    }

    pub(crate) fn program(&self) -> Option<&str> {
        match self {
            Said::Described(told) => Some(&told.program),
            Said::Unread(raw) => raw.program.as_deref(),
        }
    }

    pub(crate) fn vote(&self) -> Option<&str> {
        match self {
            Said::Described(told) => told.vote.as_deref(),
            Said::Unread(raw) => raw.vote.as_deref(),
        }
    }

    fn cast_as_vote(self, role: &str) -> Said {
        let vote = Some(role.to_owned());
        match self {
            Said::Described(told) => Said::Described(Told { vote, ..told }),
            Said::Unread(raw) => Said::Unread(Raw { vote, ..raw }),
        }
    }

    fn like_no_other(self) -> Said {
        match self {
            Said::Described(told) => Said::Described(Told {
                decoded: None,
                ..told
            }),
            unread => unread,
        }
    }
}

impl Source {
    pub(crate) async fn read(&self, target: &Subject) -> Asks {
        match target {
            Subject::Decision(d) => Asks::Decision(d.clone()),
            Subject::Op { program, payload } => {
                Asks::One(self.said(program, payload, HERE_AND_NOW).await)
            }
            Subject::Choice {
                program, approve, ..
            } => Asks::One(
                self.said(program, approve, HERE_AND_NOW)
                    .await
                    .like_no_other(),
            ),
            Subject::Vote { role, op } => Asks::One(match self.role_program(role).await {
                Ok(program) => {
                    let said = self.said(&program, op, ONCE_OTHERS_APPROVE).await;
                    said.cast_as_vote(role)
                }
                Err(why) => Said::Unread(Raw {
                    why,
                    program: None,
                    vote: Some(role.clone()),
                    payload: abi::hex(op),
                }),
            }),
            Subject::Ops(ops) => {
                let each = ops
                    .iter()
                    .map(|op| self.said(&op.program, &op.payload, HERE_AND_NOW));
                let ops = join_all(each).await;
                let groups = alike::ops(&ops);
                Asks::Several { ops, groups }
            }
        }
    }

    async fn said(&self, program: &str, bytes: &[u8], once_approved: bool) -> Said {
        let described = self
            .host
            .ask::<ProgramDescribe>((program.to_owned(), bytes.to_vec()));
        let decoded = self.decoded(program, bytes);
        let sent = self.sent(program, bytes, once_approved);
        let (described, decoded, sent) = futures::join!(described, decoded, sent);
        let description = match (described.ok().flatten(), &decoded) {
            (Some(description), _) => description,
            (None, Ok(decoded)) => read_by_schema(decoded.clone()),
            (None, Err(why)) => {
                return Said::Unread(Raw {
                    why: why.clone(),
                    program: Some(program.to_owned()),
                    vote: None,
                    payload: abi::hex(bytes),
                });
            }
        };
        let is_cut = description.fields.iter().any(|field| cut(&field.value));
        let in_full = is_cut.then(|| match &decoded {
            Ok(decoded) => decoded.to_string(),
            Err(_) => abi::hex(bytes),
        });
        let title = untailed(description.title, &description.fields);
        let facts = description.fields.into_iter().map(|field| Fact {
            value: field.value,
            label: field.label,
        });
        let told = Told {
            program: program.to_owned(),
            vote: None,
            title,
            facts: facts.collect(),
            in_full,
            decoded: decoded.ok(),
            sent: None,
        };
        Said::Described(match sent {
            Some((words, sheet)) => told.that_sends(words, &sheet),
            None => told,
        })
    }

    /// The text the op has sent and its program's words for that, in the language spoken. None from a program
    /// that says nothing of the kind, as most do of most ops.
    async fn sent(
        &self,
        program: &str,
        bytes: &[u8],
        once_approved: bool,
    ) -> Option<(Words, Sheet)> {
        let sending = || Sending {
            op: bytes.to_vec(),
            by: None,
            once_approved,
            block_time: None,
        };
        let language = spoken().language();
        let sheets = confirming_trait::ask::Sheet(sending());
        let sheets = self.host.query_of(program, sheets).await.ok()?;
        let sheet = sheet_in_language(&sheets, language)?.clone();
        let words = confirming_trait::ask::Words(sending());
        let words = self.host.query_of(program, words).await.ok()?;
        Some((in_language(&words, language)?.clone(), sheet))
    }

    async fn decoded(&self, program: &str, bytes: &[u8]) -> Result<serde_json::Value, String> {
        let interface = view::schema::read(&self.host, program)
            .await
            .map_err(|unread| words::unread(&unread))?;
        interface
            .decode_op(bytes)
            .map_err(|fault| fault.to_string())
    }

    async fn role_program(&self, role: &str) -> Result<String, String> {
        let filled = self.host.query(programs_role::ask::Filled).await;
        let filled = filled.map_err(|refusal| design::sentence(&refusal))?;
        programs_role::every_role(filled)
            .get(role)
            .cloned()
            .ok_or_else(|| words::role_unbound(role))
    }
}

fn read_by_schema(decoded: serde_json::Value) -> Description {
    let (title, arguments) = match decoded {
        serde_json::Value::String(name) => (name, serde_json::Value::Null),
        serde_json::Value::Object(only) => only.into_iter().next().unwrap_or_default(),
        other => (String::new(), other),
    };
    let field = |label: String, value| Field {
        label,
        value: Value::Text(argument(value)),
    };
    let fields = match arguments {
        serde_json::Value::Null => Vec::new(),
        serde_json::Value::Object(named) => (named.into_iter())
            .map(|(label, value)| field(label, value))
            .collect(),
        whole => vec![field(say!(arguments).to_owned(), whole)],
    };
    Description { title, fields }
}

fn argument(value: serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text,
        other => other.to_string(),
    }
}

fn accounts(value: &Value) -> Vec<u64> {
    match value {
        Value::Account(number) => vec![*number],
        Value::List(items) => items.iter().flat_map(accounts).collect(),
        _ => Vec::new(),
    }
}

fn cut(value: &Value) -> bool {
    match value {
        Value::Bytes { len, preview } => *len != preview.len() as u64,
        Value::List(items) => items.iter().any(cut),
        Value::Op { op, .. } => cut(&Value::bytes(op)),
        Value::Text(_)
        | Value::Account(_)
        | Value::Key(_)
        | Value::Program(_)
        | Value::Hash(_)
        | Value::Amount { .. }
        | Value::Item { .. }
        | Value::Time(_) => false,
    }
}

fn shown(value: &Value, called: &dyn Fn(&Principal) -> String) -> String {
    match value {
        Value::Text(text) => text.clone(),
        Value::Account(number) => called(&Principal::Account(*number)),
        Value::Key(bytes) | Value::Hash(bytes) => abi::hex(bytes),
        Value::Program(name) => name.clone(),
        Value::Amount { value, decimals } => amount(*value, *decimals),
        Value::Time(millis) => words::moment(*millis),
        Value::Bytes { len, preview } => match cut(value) {
            true => words::bytes_of(*len, &design::preview(preview)),
            false => abi::hex(preview),
        },
        Value::List(items) => {
            let items: Vec<String> = items.iter().map(|item| shown(item, called)).collect();
            items.join(", ")
        }
        Value::Op { op, .. } => shown(&Value::bytes(op), called),
        Value::Item { said, .. } => said.clone(),
    }
}

fn amount(value: u128, decimals: u8) -> String {
    let width = usize::from(decimals);
    match 10u128.checked_pow(u32::from(decimals)) {
        Some(scale) if decimals > 0 => format!("{}.{:0width$}", value / scale, value % scale),
        _ => u64::try_from(value).map_or_else(|_| value.to_string(), design::grouped),
    }
}
