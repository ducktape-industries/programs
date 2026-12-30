//! What an answer was read from, written down as the program gives it, so that whoever keeps the answer
//! hears by those rows that it may be another now, and knows nothing of how the program lays them out.
//! The trait `followed` (`crates/traits/followed`) asks it.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::open::Open;
use abi::{BlobId, HostOp, HostReply, Refusal, Scan, prefix_end};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::ctx::Frame;
use crate::implements::Called;
use crate::{Error, Program, ProgramId, QueryCtx, invalid};

pub const NAME: &str = "followed";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// What the program answers to `of`, the bytes of a question as it is sent, and the rows it read for it.
    Ask { of: Vec<u8> } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Answer(Open<Answered>) = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Answered {
    /// The answer as it is given to whoever asks plainly, or the refusal.
    pub answer: Result<Vec<u8>, Refusal>,
    /// While none of these rows is written and each program named runs the code it runs, the answer stays
    /// as it is. Where it was read from something that no row says, that thing in words.
    pub from: Result<Vec<Rows>, String>,
}

/// Rows of one program: each whose key begins with one of these.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Rows {
    pub program: ProgramId,
    pub under: Vec<Vec<u8>>,
}

pub fn answer<P: Program>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    let Query::Ask { of } = query;
    let frame = ctx.frame();
    if frame.is_written_down() {
        return Err(invalid(
            "a question asked with the rows of its answer holds no other one asked so",
        ));
    }
    let seen = Rc::new(RefCell::new(Seen::default()));
    let writes = seen.clone();
    let served = Rc::new(move |frame: &Frame, op| written_down(frame, &writes, op));
    let answer = frame.served_by(served, || crate::program::answered::<P>(ctx, &of));
    Ok(Reply::Answer(Open::of(&Answered {
        answer: answer.map_err(crate::kernel::refusal_from),
        from: seen.take().rows(),
    })))
}

fn written_down(frame: &Frame, seen: &RefCell<Seen>, op: HostOp) -> HostReply {
    let op = match op {
        HostOp::Query { program, request } => return asked(frame, seen, program, request),
        op => op,
    };
    let read = read_by(&op);
    let reply = frame.called(op);
    seen.borrow_mut()
        .note(&frame.env().program, read, is_there(&reply));
    reply
}

/// Another program's answer comes with its rows too. One that says none is asked plainly.
fn asked(frame: &Frame, seen: &RefCell<Seen>, program: ProgramId, request: Vec<u8>) -> HostReply {
    let with_its_rows = HostOp::Query {
        program: program.clone(),
        request: Called::sealed(
            NAME,
            &Query::Ask {
                of: request.clone(),
            },
        ),
    };
    let told = match frame.called(with_its_rows) {
        HostReply::Query(Ok(reply)) => answered_in(&reply),
        _ => None,
    };
    match told {
        Some(Answered { answer, from }) => {
            seen.borrow_mut().join(from);
            HostReply::Query(answer)
        }
        None => {
            let why = format!("{program} doesn't say which of its rows an answer is read from");
            seen.borrow_mut().unsaid(why);
            frame.called(HostOp::Query { program, request })
        }
    }
}

pub fn answered_in(reply: &[u8]) -> Option<Answered> {
    let Reply::Answer(answered) = abi::decode(reply).ok()?;
    answered.read()
}

enum Read {
    Nothing,
    Under(Vec<u8>),
    Blob(BlobId),
    Beside(&'static str),
}

fn read_by(op: &HostOp) -> Read {
    match op {
        HostOp::Get(key) | HostOp::CommittedGet(key) => Read::Under(key.clone()),
        HostOp::Scan(scan) | HostOp::CommittedScan(scan) => Read::Under(covering(scan)),
        HostOp::BlobGet(id) | HostOp::BlobStat(id) | HostOp::BlobRead { id, .. } => Read::Blob(*id),
        HostOp::Crypto(_) => Read::Nothing,
        HostOp::Root(_) => Read::Beside("a program's state root"),
        HostOp::Resource { .. } => Read::Beside("who owns a thing of another program"),
        _ => Read::Beside("what a node says of itself"),
    }
}

/// The longest prefix that every key a scan may take begins with.
fn covering(scan: &Scan) -> Vec<u8> {
    let covers = |prefix: &&[u8]| match (prefix_end(prefix), &scan.hi) {
        (None, _) => true,
        (Some(end), Some(hi)) => *hi <= end,
        (Some(_), None) => false,
    };
    let mut prefixes = (0..=scan.lo.len()).rev().map(|until| &scan.lo[..until]);
    prefixes.find(covers).unwrap_or_default().to_vec()
}

fn is_there(reply: &HostReply) -> bool {
    matches!(
        reply,
        HostReply::Blob(Some(_)) | HostReply::BlobHeader(Some(_)) | HostReply::Value(Some(_))
    )
}

#[derive(Default)]
struct Seen {
    under: BTreeMap<ProgramId, BTreeSet<Vec<u8>>>,
    unsaid: Option<String>,
}

impl Seen {
    fn note(&mut self, program: &str, read: Read, is_there: bool) {
        match read {
            Read::Nothing => {}
            Read::Under(prefix) if prefix.is_empty() => {
                self.unsaid(format!("{program} read all of its rows"));
            }
            Read::Under(prefix) => {
                let under = self.under.entry(program.to_owned()).or_default();
                under.insert(prefix);
            }
            Read::Blob(_) if is_there => {}
            Read::Blob(id) => {
                self.unsaid(format!(
                    "{program} read the blob {}, which isn't there",
                    abi::hex(id.digest())
                ));
            }
            Read::Beside(what) => self.unsaid(format!("{program} read {what}")),
        }
    }

    fn unsaid(&mut self, why: String) {
        self.unsaid.get_or_insert(why);
    }

    fn join(&mut self, from: Result<Vec<Rows>, String>) {
        match from {
            Ok(rows) => {
                for Rows { program, under } in rows {
                    self.under.entry(program).or_default().extend(under);
                }
            }
            Err(why) => self.unsaid(why),
        }
    }

    fn rows(self) -> Result<Vec<Rows>, String> {
        if let Some(why) = self.unsaid {
            return Err(why);
        }
        let read = self.under.into_iter().map(|(program, under)| Rows {
            program,
            under: outermost(under),
        });
        Ok(read.collect())
    }
}

/// Without each that another one covers, which comes right after it in their order.
fn outermost(prefixes: BTreeSet<Vec<u8>>) -> Vec<Vec<u8>> {
    let mut kept: Vec<Vec<u8>> = Vec::new();
    for prefix in prefixes {
        let covered = kept.last().is_some_and(|kept| prefix.starts_with(kept));
        if !covered {
            kept.push(prefix);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Range;

    #[test]
    fn a_scan_is_covered_by_what_every_key_it_may_take_begins_with() {
        let table = || Range::prefix("seat/");
        let covered = |range: Range| covering(&range.into());
        assert_eq!(covered(table()), b"seat/");
        assert_eq!(covered(table().after("seat/hall")), b"seat/");
        assert_eq!(covered(table().reverse().limit(1)), b"seat/");
        assert_eq!(covered(Range::prefix("seat/hall")), b"seat/hall");
        assert_eq!(covered(Range::new("a", Some(b"c".to_vec()))), b"");
        assert_eq!(covered(Range::new("a", None)), b"");
        assert_eq!(covered(Range::prefix([0xff, 0xff])), [0xff, 0xff]);
    }

    #[test]
    fn a_prefix_within_another_is_said_once() {
        let prefixes = ["seat/", "seat/hall", "name/1", "name/12", "seat"];
        let said = outermost(prefixes.map(|prefix| prefix.as_bytes().to_vec()).into());
        assert_eq!(said, [b"name/1".to_vec(), b"seat".to_vec()]);
    }
}
