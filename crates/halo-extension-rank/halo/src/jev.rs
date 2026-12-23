//! jev's words: each item as one line of the state and one noul question keyed by its place, the
//! scores read back or jev's refusal in its own words, its key's refusal told apart, the halves asked
//! again while jev finds the items too long, and the ranking the scores make.
use std::collections::BTreeMap;
use std::ops::Range;

use abi::role::halo::http::{Head, Method, Response};
use contract::{Asked, Candidate, Found, Match};
use serde::Deserialize;
use serde_json::{Map, Value, json};

#[derive(Debug, PartialEq)]
pub(crate) enum Unscored {
    TooLong(String),
    Failed(String),
    Refused(String),
}

#[derive(Debug, PartialEq)]
pub(crate) enum Unranked {
    Failed(String),
    Refused(String),
}

impl From<String> for Unranked {
    fn from(why: String) -> Unranked {
        Unranked::Failed(why)
    }
}

#[derive(Deserialize)]
struct Answers {
    answers: BTreeMap<String, Score>,
}

#[derive(Deserialize)]
struct Score {
    noul: Option<f64>,
}

pub(crate) struct Scoring {
    parts: Vec<Range<usize>>,
    scores: Vec<f64>,
}

impl Scoring {
    pub(crate) fn new(items: usize) -> Scoring {
        Scoring {
            parts: vec![Range {
                start: 0,
                end: items,
            }],
            scores: vec![0.0; items],
        }
    }

    pub(crate) fn next(&mut self) -> Option<Range<usize>> {
        self.parts.pop()
    }

    pub(crate) fn heard(
        &mut self,
        part: Range<usize>,
        heard: Result<Vec<f64>, Unscored>,
    ) -> Result<(), Unranked> {
        match heard {
            Ok(found) => {
                self.scores[part].copy_from_slice(&found);
                Ok(())
            }
            Err(Unscored::TooLong(why)) => {
                let half = part.len() / 2;
                if half == 0 {
                    return Err(Unranked::Failed(why));
                }
                let middle = part.start + half;
                self.parts.push(middle..part.end);
                self.parts.push(part.start..middle);
                Ok(())
            }
            Err(Unscored::Failed(why)) => Err(Unranked::Failed(why)),
            Err(Unscored::Refused(why)) => Err(Unranked::Refused(why)),
        }
    }

    pub(crate) fn scores(self) -> Vec<f64> {
        self.scores
    }
}

fn line(item: &Candidate) -> String {
    let said: Vec<&str> = [item.name.as_str(), item.text.as_str()]
        .into_iter()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    said.join(" · ")
}

pub(crate) fn head(url: &str, key: &str) -> Head {
    Head {
        method: Method::Post,
        target: url.to_owned(),
        headers: vec![
            ("authorization".to_owned(), format!("Bearer {key}")),
            ("content-type".to_owned(), "application/json".to_owned()),
        ],
    }
}

pub(crate) fn asked(question: &str, of: &[Candidate], model: &str) -> Value {
    let mut items = Map::new();
    let mut questions = Map::new();
    for (place, item) in of.iter().enumerate() {
        let key = place.to_string();
        let instructions =
            format!("Is item {key} (state.items[\"{key}\"]) relevant to state.question?");
        questions.insert(
            key.clone(),
            json!({"type": "noul", "instructions": instructions}),
        );
        items.insert(key, Value::String(line(item)));
    }
    json!({
        "model": model,
        "state": {"question": question, "items": items},
        "questions": questions,
    })
}

pub(crate) fn question(question: &str, of: &[Candidate], model: &str) -> Vec<u8> {
    asked(question, of, model).to_string().into_bytes()
}

pub(crate) fn scored(items: &[Candidate], response: &Response) -> Result<Vec<f64>, Unscored> {
    let said = String::from_utf8_lossy(&response.body);
    if !(200..300).contains(&response.status) {
        let why = refused(response.status, &said);
        if too_long(&said) {
            return Err(Unscored::TooLong(why));
        }
        return match response.status {
            401 | 403 => Err(Unscored::Refused(why)),
            _ => Err(Unscored::Failed(why)),
        };
    }
    let answer: Value = serde_json::from_str(&said)
        .map_err(|fault| Unscored::Failed(format!("jev's answer is no JSON: {fault}")))?;
    let scored = Answers::deserialize(&answer)
        .map_err(|fault| Unscored::Failed(format!("jev's answer holds no scores: {fault}")))?;
    let score = |(place, item): (usize, &Candidate)| {
        let noul = (scored.answers.get(&place.to_string())).and_then(|score| score.noul);
        noul.ok_or_else(|| Unscored::Failed(format!("jev answered no score for item {}", item.key)))
    };
    items.iter().enumerate().map(score).collect()
}

pub(crate) fn ranked(asked: &Asked, scores: Vec<f64>) -> Found {
    let mut order: Vec<(f64, &Candidate)> = scores.into_iter().zip(&asked.items).collect();
    order.sort_by(|(left, _), (right, _)| right.total_cmp(left));
    let matched = |(score, item): (f64, &Candidate)| Match {
        key: item.key.clone(),
        name: item.name.clone(),
        score,
    };
    let found = (order.into_iter().take(asked.limit as usize))
        .map(|scored| matched(scored).into())
        .collect();
    Found {
        of: asked.items.len() as u64,
        found,
    }
}

pub(crate) fn refused(status: u16, body: &str) -> String {
    let value = serde_json::from_str::<Value>(body).unwrap_or_default();
    let said = value.get("detail").or_else(|| value.get("error"));
    let words: Vec<String> = match said {
        Some(Value::String(text)) => vec![text.clone()],
        Some(Value::Object(fault)) => fault
            .get("error_type")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .into_iter()
            .collect(),
        Some(Value::Array(faults)) => faults
            .iter()
            .filter_map(|fault| fault.get("msg"))
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    };
    match words.is_empty() {
        true => format!("jev answered {status}"),
        false => format!("jev answered {status}: {}", words.join("; ")),
    }
}

pub(crate) fn too_long(body: &str) -> bool {
    let value = serde_json::from_str::<Value>(body).unwrap_or_default();
    value["detail"]["error_type"] == "max_tokens_exceeded"
}
