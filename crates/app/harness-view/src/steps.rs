//! How far a conversation had come by the times a page draws, and what it did between two of them.
//! harness counts every step; a page takes one count from another and never counts by itself.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use harness_contract::{Gist, GistTold, PageRequest, StepsBy, ToolKind, WhenNoted};
use view::prelude::*;
use working_view::story::Did;

use crate::slot::Slot;

pub(crate) const BY_NOW: u64 = u64::MAX;
const PAGE: u64 = 100;

/// The way from one moment of a conversation to a later one: its steps, and the frames they lie in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Leg {
    pub conversation: u64,
    pub steps: u64,
    pub after: u64,
    pub to: u64,
    /// The moment's time, or BY_NOW while the last frame moves on.
    until: u64,
}

impl Leg {
    pub(crate) fn span(&self) -> (u64, u64, u64) {
        (self.conversation, self.after, self.until)
    }
}

/// None while harness has yet to note the conversation.
pub(crate) type Counts = Option<Vec<StepsBy>>;

pub(crate) async fn by(host: Host, conversation: u64, times: Vec<u64>) -> Result<Counts, Error> {
    let asked = harness_contract::ask::StepsAt {
        thread: conversation,
        times,
    };
    let WhenNoted::Noted(read) = host.query(asked).await? else {
        return Ok(None);
    };
    let by = read.iter().map(|by| by.read().unwrap_or_default());
    Ok(Some(by.collect()))
}

/// How far one conversation had come: by now, and by each time that is past, which never changes once
/// harness has noted the conversation. Until then nothing is counted.
#[derive(Default)]
pub(crate) struct Steps {
    pub now: Option<StepsBy>,
    by: BTreeMap<u64, StepsBy>,
    read: Slot<()>,
}

impl Steps {
    pub(crate) fn at(&self, time: u64) -> Option<StepsBy> {
        match time {
            BY_NOW => self.now,
            time => self.by.get(&time).copied(),
        }
    }

    pub(crate) fn missing(&self, wanted: &BTreeSet<u64>) -> Vec<u64> {
        let reads_none = self.now.is_none() || self.read.is_settled();
        if reads_none {
            return Vec::new();
        }
        let missing = wanted.iter().filter(|time| self.at(**time).is_none());
        missing.copied().collect()
    }

    pub(crate) fn is_counting(&self) -> bool {
        self.by.is_empty() && self.read.follows.is_some()
    }

    pub(crate) fn read(&mut self, reading: Task<()>) {
        self.read.follows = Some(reading);
    }

    pub(crate) fn rest(&mut self) {
        self.read = Slot::default();
    }

    pub(crate) fn land(&mut self, times: &[u64], read: Result<Counts, Error>) {
        self.read.follows = None;
        let read = read.map(|read| match read {
            Some(read) => self.by.extend(times.iter().copied().zip(read)),
            None => self.now = None,
        });
        self.read.land(read);
    }

    pub(crate) fn leg(&self, conversation: u64, from: u64, to: u64) -> Option<Leg> {
        let (first, last) = (self.at(from)?, self.at(to)?);
        Some(Leg {
            conversation,
            steps: last.steps.saturating_sub(first.steps),
            after: first.frame,
            to: last.frame,
            until: to,
        })
    }
}

/// What was done on a leg, each kind of step once with how often it was taken, the most first. One
/// that goes on is read further as it does.
#[derive(Default)]
pub(crate) struct Kinds {
    did: Vec<Did>,
    through: u64,
    read: Slot<()>,
}

impl Kinds {
    pub(crate) fn after(frame: u64) -> Kinds {
        Kinds {
            through: frame,
            ..Kinds::default()
        }
    }

    pub(crate) fn missing(&self, to: u64) -> Option<(u64, u64)> {
        let is_whole = self.through >= to;
        let reads_none = is_whole || self.read.is_settled();
        (!reads_none).then_some((self.through + 1, to))
    }

    pub(crate) fn read(&mut self, reading: Task<()>) {
        self.read.follows = Some(reading);
    }

    pub(crate) fn rest(&mut self) {
        self.read = Slot::default();
    }

    pub(crate) fn refusal(&self) -> Option<&Error> {
        self.read.refused.as_ref()
    }

    pub(crate) fn did(&self) -> Vec<Did> {
        let mut did = self.did.clone();
        did.sort_by_key(|did| std::cmp::Reverse(did.times));
        did
    }

    pub(crate) fn land(&mut self, to: u64, read: Result<Vec<Gist>, Error>) {
        self.read.follows = None;
        let read = read.map(|gists| {
            gists.iter().for_each(|gist| self.count(gist));
            self.through = to;
        });
        self.read.land(read);
    }

    fn count(&mut self, gist: &Gist) {
        let mut told = gist.told.iter().filter_map(Open::read).peekable();
        while let Some(step) = told.next() {
            let (doing, kind) = match step {
                GistTold::Called { part, doing, kind } => {
                    let words = match told.peek() {
                        Some(GistTold::CameBack { call, .. }) if call == &part.call => {
                            crate::entries::step_words(&doing)
                        }
                        _ => None,
                    };
                    (words.map(str::to_owned).unwrap_or(doing), kind)
                }
                GistTold::Posted { .. } => {
                    (say!(posting_message).to_owned(), Some(ToolKind::Writes))
                }
                _ => continue,
            };
            match self.did.iter_mut().find(|did| did.doing == doing) {
                Some(did) => did.times += 1,
                None => self.did.push(Did {
                    doing,
                    kind,
                    times: 1,
                }),
            }
        }
    }
}

pub(crate) async fn gists(
    host: Host,
    conversation: u64,
    (first, last): (u64, u64),
) -> Result<Vec<Gist>, Error> {
    let mut read: Vec<Gist> = Vec::new();
    let mut after = None;
    loop {
        let asked = harness_contract::ask::Gists {
            thread: conversation,
            from: first,
            page: PageRequest {
                after,
                limit: Some(PAGE.min(last + 1 - first)),
            },
        };
        let page = host.query(asked).await?;
        let gists: Vec<Gist> = page.items.iter().filter_map(Open::read).collect();
        let is_whole = gists.last().is_some_and(|gist| gist.seq >= last);
        read.extend(gists.into_iter().filter(|gist| gist.seq <= last));
        after = page.next.filter(|_| !is_whole);
        if after.is_none() {
            return Ok(read);
        }
    }
}

#[cfg(test)]
mod tests {
    use harness_contract::GistPart;

    use super::*;

    fn by(steps: u64, frame: u64) -> StepsBy {
        StepsBy { steps, frame }
    }

    #[test]
    fn a_leg_is_one_count_taken_from_another_and_the_frames_between_the_two() {
        let mut steps = Steps {
            now: Some(by(30, 90)),
            ..Steps::default()
        };
        assert_eq!(steps.missing(&[100, 200, BY_NOW].into()), [100, 200]);
        steps.land(&[100, 200], Ok(Some(vec![by(4, 12), by(16, 50)])));
        assert!(steps.missing(&[100, 200].into()).is_empty());
        let leg = Leg {
            conversation: 7,
            steps: 12,
            after: 12,
            to: 50,
            until: 200,
        };
        assert_eq!(steps.leg(7, 100, 200), Some(leg));
        let rest = Leg {
            steps: 14,
            after: 50,
            to: 90,
            until: BY_NOW,
            ..leg
        };
        assert_eq!(steps.leg(7, 200, BY_NOW), Some(rest));
        assert_eq!(steps.leg(7, 150, 200), None);
    }

    #[test]
    fn nothing_is_counted_of_a_conversation_harness_has_yet_to_note() {
        let mut steps = Steps::default();
        let wanted = [100, BY_NOW].into();
        assert!(steps.missing(&wanted).is_empty());
        assert_eq!(steps.leg(7, 100, BY_NOW), None);
        steps.now = Some(by(30, 90));
        assert_eq!(steps.missing(&wanted), [100]);
        steps.land(&[100], Ok(None));
        assert!(
            steps.missing(&wanted).is_empty(),
            "until a count stands again"
        );
        steps.now = Some(by(30, 90));
        assert_eq!(steps.missing(&wanted), [100], "no zero was kept");
    }

    #[test]
    fn kinds_are_counted_a_refused_step_too_and_go_on_from_the_last_frame_counted() {
        let called = |seq: u64, doing: &str| {
            let told = GistTold::Called {
                part: GistPart {
                    call: format!("call-{seq}"),
                    nth: 0,
                },
                doing: doing.to_owned(),
                kind: Some(ToolKind::Looks),
            };
            let refused = GistTold::Refused {
                call: format!("call-{seq}"),
                parts: Vec::new(),
            };
            Gist {
                seq,
                time: seq,
                told: vec![Open::of(&told), Open::of(&refused)],
            }
        };
        let mut kinds = Kinds::after(3);
        assert_eq!(kinds.missing(5), Some((4, 5)));
        kinds.land(
            5,
            Ok(vec![called(4, "reading a file"), called(5, "execute")]),
        );
        assert_eq!(kinds.missing(5), None);
        assert_eq!(kinds.missing(6), Some((6, 6)));
        kinds.land(6, Ok(vec![called(6, "execute")]));
        let did: Vec<(String, u64)> = (kinds.did().into_iter())
            .map(|did| (did.doing, did.times))
            .collect();
        let expected = [("execute".to_owned(), 2), ("reading a file".to_owned(), 1)];
        assert_eq!(did, expected);
    }
}
