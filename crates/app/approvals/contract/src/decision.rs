//! A decision asks for a person's judgement. Neither answer sends an op on their behalf.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Decision {
    pub about: String,
    pub points: Vec<Point>,
    pub instead_of: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Point {
    pub asks: Option<String>,
    pub today: String,
    pub yes: Side,
    pub no: Side,
    pub costs: Option<String>,
    pub undo: Undo,
    pub recommends_yes: bool,
    pub why: String,
    pub pictures: Vec<Picture>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Side {
    pub says: String,
    pub does: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Undo {
    Can { how: String },
    Cannot { why: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Picture {
    pub path: String,
    pub snapshot: [u8; 32],
    pub alt: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum DecisionAnswer {
    /// Zero-based positions. A point left out is a no.
    Points {
        yes: Vec<u32>,
    },
    Words {
        text: String,
    },
    Cleared,
}

impl Point {
    pub fn side(&self, yes: bool) -> &Side {
        if yes { &self.yes } else { &self.no }
    }

    pub fn reversible(&self) -> bool {
        matches!(self.undo, Undo::Can { .. })
    }

    pub fn initial(&self) -> Option<bool> {
        (!self.recommends_yes || self.reversible()).then_some(self.recommends_yes)
    }
}

impl DecisionAnswer {
    pub fn single(yes: bool) -> Self {
        Self::Points {
            yes: if yes { vec![0] } else { Vec::new() },
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Self::Points { yes } if yes.is_empty() => "No to all".into(),
            Self::Points { yes } => {
                let points = yes
                    .iter()
                    .map(|i| (u64::from(*i) + 1).to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("Yes to {points}, no to the rest")
            }
            Self::Words { text } => text.clone(),
            Self::Cleared => "Clear without answering".into(),
        }
    }
}

use crate::Response;

/// Mutable facts to read afresh even when the question itself is cached.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DecisionContext {
    pub next: Option<u64>,
    pub work: Option<String>,
}

impl Decision {
    pub fn quick(&self) -> Option<&Point> {
        match self.points.as_slice() {
            [p] if p.reversible() => Some(p),
            _ => None,
        }
    }

    pub fn status(&self, answer: Option<&Response>) -> String {
        match answer {
            Some(Response::Decided { yes }) if yes.is_empty() => "No".into(),
            Some(Response::Decided { yes }) if yes.len() == self.points.len() => "Yes".into(),
            Some(Response::Decided { yes }) => {
                format!("{} of {} yes", yes.len(), self.points.len())
            }
            Some(Response::Cleared) => "Cleared".into(),
            Some(_) => "Answered".into(),
            None => "Replaced".into(),
        }
    }

    pub fn outcome(&self, answer: &Response) -> String {
        match answer {
            Response::Decided { yes } => self
                .points
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let picked = yes.contains(&(i as u32));
                    let question = p.asks.as_ref().map(|q| format!("{q} ")).unwrap_or_default();
                    let word = if picked { "Yes" } else { "No" };
                    format!("{question}{word}: {}", p.side(picked).says)
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Response::Said { at } => format!(
                "Answered in the conversation: {at}. Read the reply before acting; only a clear yes is a yes."
            ),
            Response::Wrote { text } => {
                format!("Answered in words (only a clear yes is a yes): {text}")
            }
            Response::Cleared => "Cleared without a yes. Do not ask again.".into(),
            _ => self.status(Some(answer)),
        }
    }
}
