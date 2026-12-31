//! email's carrier on Cloudflare: what `worker.js` asks of it, one question at a time, each words in
//! JSON with bytes beside them. `README.md` of email, § Connect a domain, sets it up.
pub mod carrier;
pub mod cloudflare;
#[cfg(target_arch = "wasm32")]
mod exports;
#[cfg(test)]
mod tests;

use carrier::{Arrival, Carrier};
use email_contract::{
    Handed, OpenMailbox, Outcome, Said, Sealing, ToWrite, framed, told_asked, told_letter, unframed,
};
use mail::sealing::RANDOM;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Asked {
    seed: String,
    network: String,
    program: String,
    #[serde(flatten)]
    ask: Ask,
}

#[derive(Deserialize)]
#[serde(tag = "does", rename_all = "snake_case")]
enum Ask {
    /// The two public keys.
    Keys,
    /// A mail that came to `address`; beside it `RANDOM` random bytes, the `open` bytes the door
    /// answered of the address, and the mail. `older` where that door knows no `/sealing/` and answered
    /// `/mailbox/`. Answers what to say at the door, or `nobody`.
    Came {
        address: String,
        open: usize,
        #[serde(default)]
        older: bool,
    },
    /// The network told of a letter an app asked for, at `path`; beside it what the door answered there.
    /// Answers what to say at the door, or `nothing` where none waits to be written.
    Wrote { path: String },
    /// The network told of a letter at `path`. Answers it, or null, and what to say at the door.
    Took { path: String },
    /// What the door handed over. Answers the message to send, or null, with its files beside it,
    /// and how many bytes of what was handed over `went` needs again.
    Letter,
    /// What became of a letter; beside it the bytes `letter` named. Answers what to say at the door.
    Went { letter: Letter, how: How },
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Letter {
    mail: u64,
    attempt: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum How {
    Sent(Option<String>),
    Refused(String),
    NotOpened,
}

pub struct Answer {
    pub words: Value,
    pub bytes: Vec<u8>,
}

impl Answer {
    fn of(words: Value) -> Answer {
        Answer {
            words,
            bytes: Vec::new(),
        }
    }
}

pub fn answer(asked: &[u8], bytes: Vec<u8>) -> Answer {
    answered(asked, bytes).unwrap_or_else(|error| Answer::of(json!({ "error": error })))
}

fn answered(asked: &[u8], bytes: Vec<u8>) -> Result<Answer, String> {
    let asked: Asked = serde_json::from_slice(asked).map_err(|fault| fault.to_string())?;
    let carrier = abi::unhex(&asked.seed)
        .and_then(|seed| Carrier::of(&seed, &asked.network, &asked.program))
        .ok_or("SEED is not 32 random bytes in hex")?;
    match asked.ask {
        Ask::Keys => Ok(Answer::of(json!({
            "signs": abi::hex(&carrier.signs()),
            "opens": abi::hex(&carrier.opens()),
        }))),
        Ask::Came {
            address,
            open,
            older,
        } => came(&carrier, &address, (open, older), bytes),
        Ask::Wrote { path } => wrote(&carrier, &path, &bytes),
        Ask::Took { path } => Ok(took(&carrier, &path)),
        Ask::Letter => Ok(letter(&carrier, bytes)),
        Ask::Went { letter, how } => went(&carrier, letter, how, &bytes),
    }
}

fn said(carrier: &Carrier, words: Value, said: Said) -> Answer {
    Answer {
        words,
        bytes: framed(&carrier.signed(said), &[]),
    }
}

fn came(
    carrier: &Carrier,
    address: &str,
    (open, older): (usize, bool),
    mut bytes: Vec<u8>,
) -> Result<Answer, String> {
    let (random, rest) = (bytes.split_first_chunk::<RANDOM>()).ok_or("no random bytes")?;
    let (open, raw) = rest.split_at_checked(open).ok_or("no answer of the door")?;
    let (random, before) = (*random, bytes.len() - raw.len());
    let read = match older {
        true => abi::decode::<Option<OpenMailbox>>(open).map(|open| open.map(Sealing::from)),
        false => abi::decode(open),
    };
    let open: Option<Sealing> = read.map_err(|fault| fault.sentence)?;
    let Some(open) = open else {
        return Ok(Answer::of(json!({ "nobody": true })));
    };
    bytes.drain(..before);
    let arrival = Arrival {
        address,
        confirmed: cloudflare::confirmed(&bytes),
        raw: bytes,
    };
    let (signed, parts) = carrier.came(&open, arrival, &random)?;
    let parts: Vec<_> = parts.iter().map(Vec::as_slice).collect();
    Ok(Answer {
        words: json!({}),
        bytes: framed(&signed, &parts),
    })
}

fn wrote(carrier: &Carrier, path: &str, letter: &[u8]) -> Result<Answer, String> {
    let (mailbox, id) = told_asked(path).ok_or("the path names no letter")?;
    let letter: Option<ToWrite> = abi::decode(letter).map_err(|fault| fault.sentence)?;
    let Some(letter) = letter.filter(|letter| letter.slip.id == id) else {
        return Ok(Answer::of(json!({ "nothing": true })));
    };
    let (how, parts) = carrier.wrote(&letter);
    let signed = carrier.signed(Said::Wrote { mailbox, id, how });
    let parts: Vec<_> = parts.iter().map(Vec::as_slice).collect();
    Ok(Answer {
        words: json!({}),
        bytes: framed(&signed, &parts),
    })
}

fn took(carrier: &Carrier, path: &str) -> Answer {
    let Some((mail, attempt)) = told_letter(path) else {
        return Answer::of(json!({ "letter": null }));
    };
    let words = json!({ "letter": Letter { mail, attempt } });
    said(carrier, words, Said::Took { mail, attempt })
}

fn letter(carrier: &Carrier, bytes: Vec<u8>) -> Answer {
    let opened = unframed::<Handed>(&bytes).and_then(|(handed, body)| {
        let opened = carrier.opened(&handed, body)?;
        Some((handed, opened, bytes.len() - body.len()))
    });
    drop(bytes);
    let read = opened.and_then(|(handed, opened, before)| {
        let letter = carrier.letter(&handed, &opened)?;
        let ours = carrier.reference(&handed.address, handed.thread);
        Some((letter, ours, before))
    });
    let Some((letter, ours, handed)) = read else {
        return Answer::of(json!({ "message": null, "handed": 0 }));
    };
    let (message, files) = cloudflare::message(letter, &ours);
    Answer {
        words: json!({ "message": message, "handed": handed }),
        bytes: files,
    }
}

fn went(carrier: &Carrier, letter: Letter, how: How, handed: &[u8]) -> Result<Answer, String> {
    let handed = || {
        let read = unframed::<Handed>(handed);
        read.map(|(handed, _)| handed)
            .ok_or("no letter was handed over")
    };
    let Letter { mail, attempt } = letter;
    let how = match how {
        How::Sent(id) => carrier.sent(&handed()?, id.as_deref()),
        How::Refused(why) => (carrier.refused(&handed()?, attempt, &why))
            .ok_or("the letter is not sealed to this carrier")?,
        How::NotOpened => Outcome::NotOpened,
    };
    let words = json!({});
    Ok(said(carrier, words, Said::Went { mail, attempt, how }))
}
