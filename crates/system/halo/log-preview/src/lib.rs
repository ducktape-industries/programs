//! What a computer shows its owner before they let somebody read a log. The owner signs `show` on the computer's
//! logs lane, opens the answer here, shows every line and, only on a yes, sends `proof` in `AnswerLogAsk`.
use abi::role::halo::{LogLines, LogShow, LogShown};
use delivery::Pending;
use halo_contract::{LINES_TO_SEE, LogAsked, LogSeen};
use sha2::{Digest as _, Sha256};

const SHOWN_WITH_CURSOR: usize = 1 + 4 + 4 + LogLines::BYTES + 1 + 8;
const X25519_HEADER: usize = 168;
const TWO_CHUNK_TAGS: usize = 2 * 16;
const FULL: usize = X25519_HEADER + delivery::PAYLOAD_NONCE + SHOWN_WITH_CURSOR + TWO_CHUNK_TAGS;

pub struct Preview {
    key: Pending,
    show: LogShow,
    file: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Unshown {
    Empty,
    Unreadable,
}

impl Preview {
    pub fn new(fresh_seed: [u8; delivery::KEY], ask: &LogAsked) -> Self {
        let key = Pending::from_seed(fresh_seed);
        let show = LogShow {
            to: key.recipient(),
            program: ask.program.clone(),
            before: ask.before,
            lines: ask.lines,
        };
        Self {
            key,
            show,
            file: Vec::new(),
        }
    }

    pub fn show(&self) -> &LogShow {
        &self.show
    }

    pub fn opened(&mut self) {
        self.file.clear();
    }

    pub fn bytes(&mut self, bytes: &[u8]) -> Result<(), Unshown> {
        if bytes.len() > FULL - self.file.len() {
            return Err(Unshown::Unreadable);
        }
        self.file.extend_from_slice(bytes);
        Ok(())
    }

    pub fn finish(self) -> Result<Seen, Unshown> {
        let bytes = self
            .key
            .accept(&self.file)
            .map_err(|_| Unshown::Unreadable)?;
        let answer: LogShown = abi::decode(&bytes).map_err(|_| Unshown::Unreadable)?;
        let lines = answer
            .ok()
            .and_then(|lines| lines.read())
            .ok_or(Unshown::Unreadable)?;
        Seen::of(&self.show, &lines.text)
    }
}

pub struct Seen {
    lines: Vec<Line>,
    proof: LogSeen,
}

pub struct Line {
    pub number: u64,
    pub millis: u64,
    pub micros: u32,
    pub run: Option<u64>,
    pub by: String,
    pub text: String,
}

impl Line {
    fn read(row: &str) -> Option<Self> {
        let mut parts = row.splitn(5, ' ');
        let number = parts.next()?.parse().ok()?;
        let time = chrono::DateTime::parse_from_rfc3339(parts.next()?).ok()?;
        let run = match parts.next()? {
            "-" => None,
            run => Some(run.parse().ok()?),
        };
        let by = parts.next()?;
        if !matches!(by, "halo" | "program") {
            return None;
        }
        let text = parts.next()?;
        if text
            .chars()
            .any(|letter| letter.is_control() && letter != '\t')
        {
            return None;
        }
        Some(Self {
            number,
            millis: time.timestamp_millis().try_into().ok()?,
            micros: time.timestamp_subsec_micros(),
            run,
            by: by.to_owned(),
            text: text.to_owned(),
        })
    }
}

impl Seen {
    fn of(show: &LogShow, text: &str) -> Result<Self, Unshown> {
        if text.is_empty() {
            return Err(Unshown::Empty);
        }
        let partial = text.len() > LogLines::BYTES || !text.ends_with('\n');
        if partial {
            return Err(Unshown::Unreadable);
        }
        let mut lines = Vec::new();
        let mut before = 0;
        for row in text.split_terminator('\n') {
            if lines.len() >= show.lines.min(LINES_TO_SEE) as usize {
                return Err(Unshown::Unreadable);
            }
            let line = Line::read(row).ok_or(Unshown::Unreadable)?;
            if line.number < before {
                return Err(Unshown::Unreadable);
            }
            before = line.number.checked_add(1).ok_or(Unshown::Unreadable)?;
            lines.push(line);
        }
        if show.before.is_some_and(|end| before > end) {
            return Err(Unshown::Unreadable);
        }
        let proof = LogSeen {
            before,
            lines: lines.len() as u32,
            sha256: Sha256::digest(text.as_bytes()).into(),
        };
        Ok(Self { lines, proof })
    }

    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    pub fn proof(&self) -> &LogSeen {
        &self.proof
    }
}

#[cfg(test)]
mod tests {
    use abi::open::Open;
    use delivery::Seeds;

    use super::*;

    const ROW: &str = "7 2026-12-31T23:44:35.111222Z - halo  spaced\twords \n";

    fn preview() -> Preview {
        let ask = LogAsked {
            ask: 9,
            by: 12,
            program: "example/mail".into(),
            lines: 1,
            before: Some(8),
            since_ms: 42,
        };
        Preview::new([7; 32], &ask)
    }

    fn file(to: [u8; 32], text: String) -> Vec<u8> {
        let answer: LogShown = Ok(Open::of(&LogLines {
            text,
            older: Some(7),
        }));
        let seeds = Seeds::of(&[1; Seeds::DRAWN]);
        delivery::seal(to, &seeds, &abi::encode(&answer)).unwrap()
    }

    #[test]
    fn a_full_answer_fits() {
        let mut ask = preview();
        let bytes = file(ask.show().to, "a".repeat(LogLines::BYTES));
        assert_eq!(bytes.len(), FULL);
        ask.bytes(&bytes).unwrap();
        assert_eq!(ask.bytes(&[0]), Err(Unshown::Unreadable));
    }

    #[test]
    fn the_proof_is_of_all_the_bytes_of_only_the_last_stream() {
        let mut ask = preview();
        let bytes = file(ask.show().to, ROW.to_owned());
        ask.bytes(&bytes[..10]).unwrap();
        ask.opened();
        for part in bytes.chunks(9) {
            ask.bytes(part).unwrap();
        }
        let seen = ask.finish().unwrap();
        assert_eq!(seen.lines()[0].text, " spaced\twords ");
        assert_eq!(seen.lines()[0].micros, 111222);
        assert_eq!(
            *seen.proof(),
            LogSeen {
                before: 8,
                lines: 1,
                sha256: Sha256::digest(ROW.as_bytes()).into()
            }
        );
    }

    #[test]
    fn nothing_to_allow_from_a_partial_foreign_empty_or_out_of_range_answer() {
        let mut ask = preview();
        let bytes = file(ask.show().to, ROW.to_owned());
        ask.bytes(&bytes[..bytes.len() - 1]).unwrap();
        assert!(ask.finish().is_err());
        let mut ask = preview();
        ask.bytes(&file(delivery::public(&[3; 32]), ROW.to_owned()))
            .unwrap();
        assert!(ask.finish().is_err());
        for text in [
            "",
            ROW.trim_end(),
            &ROW.repeat(2),
            &ROW.replacen('7', "8", 1),
            "7 invalid\n",
        ] {
            let mut ask = preview();
            ask.bytes(&file(ask.show().to, text.to_owned())).unwrap();
            assert!(ask.finish().is_err());
        }
    }
}
