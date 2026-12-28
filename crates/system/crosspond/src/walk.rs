//! Rows proven a page of the log a question, from its newest close back until each is found or the log
//! ends, whoever answers the pages: this network's own node, or another network's public one.
use ::program::{Error, invalid, wrong_state};
use abi::prove::{Asked, Found, Proved};

use crate::Header;

/// A row to be proven under the newest close: the value it has to hold there, the height it was
/// written at, and whether it is worth looking for only beside another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sought {
    pub key: Vec<u8>,
    value: Option<Vec<u8>>,
    pub since: Option<u64>,
    beside: bool,
}

impl Sought {
    pub fn newest(key: Vec<u8>) -> Sought {
        Sought {
            key,
            value: None,
            since: None,
            beside: false,
        }
    }

    pub fn holding(key: Vec<u8>, value: Vec<u8>) -> Sought {
        Sought {
            value: Some(value),
            ..Sought::newest(key)
        }
    }

    pub fn since(self, since: Option<u64>) -> Sought {
        Sought { since, ..self }
    }

    pub fn beside(self) -> Sought {
        Sought {
            beside: true,
            ..self
        }
    }

    fn asked(&self, before: Option<u64>) -> Asked {
        Asked {
            key: self.key.clone(),
            value: None,
            before,
        }
    }

    fn settles(&self, close: u64, found: Found) -> Found {
        let written_after = self.since.is_some_and(|since| since > close);
        match found {
            Found::Before(_) | Found::Unheld if written_after => Found::Absent,
            Found::Written { value, proof } => {
                let another = (self.value.as_ref()).is_some_and(|held| !value.starts_with(held));
                match another {
                    true => Found::Absent,
                    false => Found::Written { value, proof },
                }
            }
            told => told,
        }
    }
}

pub struct Walked {
    pub close: u64,
    pub header: Header,
    pub found: Vec<Found>,
}

pub async fn walk(
    rows: Vec<Sought>,
    mut page: impl AsyncFnMut(Vec<Asked>) -> Result<(u64, Proved), Error>,
) -> Result<Walked, Error> {
    let mut found: Vec<Option<Found>> = vec![None; rows.len()];
    let mut before: Vec<Option<u64>> = vec![None; rows.len()];
    let mut under: Option<u64> = None;
    loop {
        let open: Vec<usize> = (0..rows.len()).filter(|at| found[*at].is_none()).collect();
        let asked = open.iter().map(|at| rows[*at].asked(before[*at])).collect();
        let (close, Proved { header, rows: told }) = page(asked).await?;
        let another_close = under.is_some_and(|under| under != close);
        if another_close {
            found = vec![None; rows.len()];
            before = vec![None; rows.len()];
            under = None;
            continue;
        }
        if told.len() != open.len() {
            return Err(invalid("the proof must answer just the rows asked"));
        }
        for (at, row) in open.into_iter().zip(told) {
            if row.key != rows[at].key {
                return Err(invalid("the proof names another row than the one asked"));
            }
            match rows[at].settles(close, row.found) {
                Found::Before(end) => {
                    if before[at].is_some_and(|before| end >= before) {
                        return Err(invalid("the proof did not advance its cursor"));
                    }
                    before[at] = Some(end);
                }
                Found::Unheld => {
                    return Err(wrong_state(format!(
                        "the node holds too little of its log to prove a row of crosspond: {}",
                        String::from_utf8_lossy(&row.key)
                    )));
                }
                settled => found[at] = Some(settled),
            }
        }
        let mut alone = rows.iter().zip(&found).filter(|(row, _)| !row.beside);
        if alone.all(|(_, found)| *found == Some(Found::Absent)) {
            found.fill(Some(Found::Absent));
        }
        if found.iter().all(Option::is_some) {
            return Ok(Walked {
                close,
                header,
                found: found.into_iter().flatten().collect(),
            });
        }
        under = Some(close);
    }
}
