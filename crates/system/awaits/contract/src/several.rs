//! A call whose op set one or more pieces of work going, each of which other calls may wait for too:
//! the call ends once the last of them is over. The end of a piece reads every call that waits for
//! it, so a piece is something few calls start, never one that any account may pile calls on.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx};
use std::collections::BTreeSet;
use store::{Map, Set};

use crate::{Ending, Ends, Ticket, WorkEnd, WorkWent};

/// What a call still waits for, and how what is over went.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Left {
    pub pieces: u64,
    pub over: Vec<(WorkWent, String)>,
}

/// The two tables a program keeps such calls in, each by a prefix of its own.
pub struct Several {
    name: &'static str,
    pub left: Map<Ticket, Left>,
    pub waited: Set<(Vec<u8>, Ticket)>,
}

impl Several {
    pub const fn new(left: &'static str, waited: &'static str) -> Several {
        Several {
            name: left,
            left: Map::new(left),
            waited: Set::new(waited),
        }
    }

    pub fn ending(
        &self,
        by: &impl Ends,
        pieces: &[impl BorshSerialize],
        about: Option<String>,
    ) -> Result<(), Error> {
        let ticket = match by.called_as() {
            Some(ticket) if !pieces.is_empty() => ticket,
            _ => return by.ending(Ending::Now),
        };
        let ctx = by.frame();
        let pieces: BTreeSet<Vec<u8>> = pieces.iter().map(abi::encode).collect();
        let left = Left {
            pieces: pieces.len() as u64,
            over: Vec::new(),
        };
        for piece in pieces {
            self.waited.insert(ctx, &(piece, ticket));
        }
        self.left.put(ctx, &ticket, &left);
        by.ending(Ending::later(&(self.name, ticket), about))
    }

    pub fn goes_on(
        &self,
        by: &impl Ends,
        piece: &impl BorshSerialize,
        next: &impl BorshSerialize,
    ) -> Result<(), Error> {
        let ctx: &ExecCtx = by.frame();
        let (piece, next) = (abi::encode(piece), abi::encode(next));
        for (_, ticket) in self.waited.scan(ctx, self.waited.prefix_of(&piece))? {
            self.waited.remove(ctx, &(piece.clone(), ticket));
            self.waited.insert(ctx, &(next.clone(), ticket));
        }
        Ok(())
    }

    pub fn over(
        &self,
        by: &impl Ends,
        piece: &impl BorshSerialize,
        outcome: WorkEnd,
    ) -> Result<bool, Error> {
        let ctx: &ExecCtx = by.frame();
        let piece = abi::encode(piece);
        let waiting = self.waited.scan(ctx, self.waited.prefix_of(&piece))?;
        let any = !waiting.is_empty();
        for (_, ticket) in waiting {
            self.waited.remove(ctx, &(piece.clone(), ticket));
            let Some(mut left) = self.left.get(ctx, &ticket)? else {
                continue;
            };
            left.over.push((outcome.went, outcome.said.clone()));
            if (left.over.len() as u64) < left.pieces {
                self.left.put(ctx, &ticket, &left);
                continue;
            }
            self.left.remove(ctx, &ticket);
            by.end(&(self.name, ticket), in_all(&outcome, left))?;
        }
        Ok(any)
    }
}

fn in_all(last: &WorkEnd, left: Left) -> WorkEnd {
    if left.pieces == 1 {
        return last.clone();
    }
    let words = |over: &[&(WorkWent, String)]| {
        let said: Vec<&str> = over.iter().map(|(_, said)| said.as_str()).collect();
        said.join("; ")
    };
    let not_done: Vec<&(WorkWent, String)> = left
        .over
        .iter()
        .filter(|(went, _)| *went != WorkWent::Done)
        .collect();
    let Some((first, _)) = not_done.first() else {
        let every: Vec<&(WorkWent, String)> = left.over.iter().collect();
        return WorkEnd::done(words(&every));
    };
    let alike = not_done.iter().all(|(went, _)| went == first);
    let went = match alike {
        true => *first,
        false => WorkWent::Failed,
    };
    let done = left.over.len() - not_done.len();
    WorkEnd {
        went,
        said: format!("{done} of {} are done; {}", left.pieces, words(&not_done)),
        link: None,
        data: None,
    }
}

#[cfg(test)]
mod tests {
    use program::{Cause, Env, MockHost};

    use super::*;

    const CALLS: Several = Several::new("calls/", "pieces/");

    #[test]
    fn a_piece_named_twice_is_waited_for_once() {
        let host = MockHost::default();
        let ctx = host.exec(Env {
            cause: Cause::Call { ticket: 7 },
            ..MockHost::env("shop")
        });
        CALLS.ending(&ctx, &["a", "a"], None).unwrap();
        let left = CALLS.left.get(&ctx, &7).unwrap();
        assert_eq!(left.map(|left| left.pieces), Some(1));
        assert!(CALLS.over(&ctx, &"a", WorkEnd::done("ready")).unwrap());
        assert_eq!(CALLS.left.get(&ctx, &7).unwrap(), None);
    }

    #[test]
    fn a_call_ends_with_the_piece_its_own_went_on_as() {
        let host = MockHost::default();
        let ctx = host.exec(Env {
            cause: Cause::Call { ticket: 7 },
            ..MockHost::env("shop")
        });
        CALLS.ending(&ctx, &["order"], None).unwrap();
        CALLS.goes_on(&ctx, &"order", &"parcel").unwrap();
        assert!(!CALLS.over(&ctx, &"order", WorkEnd::done("sent")).unwrap());
        assert!(CALLS.left.get(&ctx, &7).unwrap().is_some());
        assert!(
            CALLS
                .over(&ctx, &"parcel", WorkEnd::done("arrived"))
                .unwrap()
        );
        assert_eq!(CALLS.left.get(&ctx, &7).unwrap(), None);
    }
}
