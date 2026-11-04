//! A literal search's patterns and how its hits answer: the patterns sought with their case, the
//! answer mode, and each hit as a tool shows it.
use std::borrow::Cow;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use ::program::{Error, invalid};
use serde::Deserialize;
use serde_json::{Value, json};
use store::LISTED;

use crate::grep::Fold;

pub struct Sought {
    pub patterns: Vec<String>,
    pub fold: Fold,
    pub named: bool,
}

pub fn sought(
    tool: &str,
    pattern: Option<String>,
    patterns: Option<Vec<String>>,
    ignore_case: Option<bool>,
) -> Result<Sought, Error> {
    let named = patterns.is_some();
    let patterns: Vec<String> = pattern
        .into_iter()
        .chain(patterns.into_iter().flatten())
        .collect();
    if patterns.is_empty() {
        return Err(invalid(format!("{tool} looks for a pattern or patterns")));
    }
    if patterns.iter().any(String::is_empty) {
        return Err(invalid(format!(
            "{tool} looks for a pattern that is not empty"
        )));
    }
    let fold = match ignore_case.unwrap_or(false) {
        true => Fold::Ascii,
        false => Fold::Exact,
    };
    Ok(Sought {
        patterns,
        fold,
        named,
    })
}

pub fn named(patterns: &[String], indices: &[u32]) -> Value {
    let names: Vec<&String> = indices
        .iter()
        .filter_map(|index| patterns.get(*index as usize))
        .collect();
    json!(names)
}

pub fn patterns_schema() -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": "instead of pattern or beside it: several literal texts to find in one read; each hit then names the ones its line holds" })
}

pub fn ignore_case_schema() -> Value {
    json!({ "type": "boolean", "description": "match ASCII letters in either case, A-Z as a-z; every other character matches only as written; false if omitted" })
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Files,
    Count,
    Lines,
}

pub const LINE_BYTES: usize = 500;

pub fn mode_schema() -> Value {
    json!({ "type": "string", "enum": ["files", "count", "lines"], "description": format!("files: each path holding a hit, once (the default); count: each such path with its number of hits; lines: each matching line with its path and line number, one longer than {LINE_BYTES} bytes cut to the {LINE_BYTES} from its first match, line_bytes then naming its length") })
}

pub fn grep_limit_schema() -> Value {
    json!({ "type": "integer", "minimum": 1, "description": format!("at most this many answers a page: paths in files and count, lines in lines; {LISTED} if omitted") })
}

pub fn answers(limit: Option<u64>) -> Result<usize, Error> {
    match limit.unwrap_or(LISTED) {
        0 => Err(invalid("a limit is a number of answers from 1")),
        limit => Ok(usize::try_from(limit).unwrap_or(usize::MAX)),
    }
}

pub fn matched(path: String, hits: Option<u64>) -> Value {
    match hits {
        Some(hits) => json!({ "path": path, "hits": hits }),
        None => json!(path),
    }
}

impl Sought {
    pub fn shown(&self, path: &str, line: Option<u64>, text: &str, held: &[u32]) -> Value {
        let mut hit = json!({ "path": path, "line": line, "text": self.cut(text) });
        if text.len() > LINE_BYTES {
            hit["line_bytes"] = json!(text.len());
        }
        if self.named {
            hit["patterns"] = named(&self.patterns, held);
        }
        hit
    }

    fn cut<'a>(&self, text: &'a str) -> Cow<'a, str> {
        if text.len() <= LINE_BYTES {
            return Cow::Borrowed(text);
        }
        let seen = match self.fold {
            Fold::Exact => Cow::Borrowed(text),
            Fold::Ascii => Cow::Owned(text.to_ascii_lowercase()),
        };
        let first = self
            .patterns
            .iter()
            .filter_map(|pattern| match self.fold {
                Fold::Exact => seen.find(pattern.as_str()),
                Fold::Ascii => seen.find(&pattern.to_ascii_lowercase()),
            })
            .min()
            .unwrap_or(0);
        let start = floor(text, first);
        let end = floor(text, start + LINE_BYTES);
        let before = if start > 0 { "…" } else { "" };
        let after = if end < text.len() { "…" } else { "" };
        Cow::Owned(format!("{before}{}{after}", &text[start..end]))
    }
}

fn floor(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}
