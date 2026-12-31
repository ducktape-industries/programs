//! The frames of a conversation held to be drawn, by their number and in no one run, since the steps
//! of one stretch may be open and those of the next folded away. How a call ended is kept when the
//! frame that said so is let go, for the row of the call is often drawn long before that frame.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::open::Open;
use harness_contract::{Body, Frame, Gist, GistTold, HarnessNotice};
use view::Task;

use crate::entries::{CameBack, Entry, Share, of_a_frame, said_at_its_end, shared};

/// The first and the last of a run of frames.
pub(crate) type Span = (u64, u64);

pub(crate) struct Held {
    pub frame: Rc<Frame>,
    pub entries: Rc<Vec<Entry>>,
    details: std::cell::OnceCell<crate::spoken::Words>,
    _delivery: Option<Task<()>>,
}

impl Held {
    /// Only an open summary or instruction needs its words read.
    pub(crate) fn details(&self) -> &crate::spoken::Words {
        self.details
            .get_or_init(|| crate::spoken::Words::of(&crate::news::details(&self.frame.body)))
    }
}

#[derive(Default)]
pub(crate) struct Frames {
    held: BTreeMap<u64, Held>,
    came: BTreeMap<String, CameBack>,
    /// The frame each call was made in and whether it preceded what that frame told.
    made: BTreeMap<String, (u64, bool)>,
    drawn: BTreeSet<u64>,
}

impl Frames {
    pub(crate) fn get(&self, seq: u64) -> Option<&Held> {
        self.held.get(&seq)
    }

    /// The frames before this one that are held, the nearest first.
    pub(crate) fn before(&self, seq: u64) -> impl Iterator<Item = &Held> {
        self.held.range(..seq).rev().map(|(_, held)| held)
    }

    pub(crate) fn told_after(&self, after: u64, through: u64) -> Vec<u64> {
        self.held
            .range((
                std::ops::Bound::Excluded(after),
                std::ops::Bound::Included(through),
            ))
            .filter_map(|(&seq, held)| {
                held.entries
                    .iter()
                    .any(|entry| !entry.is_a_step())
                    .then_some(seq)
            })
            .collect()
    }

    /// The frame a call was made in, where that was read.
    pub(crate) fn made(&self, call: &str) -> Option<(u64, bool)> {
        self.made.get(call).copied()
    }

    /// How a call ended, where a frame that was read says it.
    pub(crate) fn came_back(&self, call: &str) -> Option<&CameBack> {
        self.came.get(call)
    }

    pub(crate) fn end_of(&self, call: &str) -> Option<&Rc<Frame>> {
        let mut frames = self.held.values().rev().map(|held| &held.frame);
        frames.find(|frame| match &frame.body {
            Body::Harness {
                notice: HarnessNotice::Call { call: of, said, .. },
            } => of == call && said_at_its_end(said).is_some(),
            body => body.ends() == Some(call),
        })
    }

    pub(crate) fn hold(
        &mut self,
        frames: Vec<Frame>,
        gists: &[Gist],
        mut follow: impl FnMut(u64) -> Task<()>,
    ) {
        for frame in frames {
            let gist = gists.iter().find(|gist| gist.seq == frame.seq);
            let told = gist.into_iter().flat_map(|gist| &gist.told);
            let told: Vec<GistTold> = told.filter_map(Open::read).collect();
            let came_back = CameBack::of(&frame, &told);
            self.came
                .extend(came_back.map(|came| (came.call.clone(), came)));
            let entries = of_a_frame(&frame, &told);
            self.calls(frame.seq, &entries);
            let can_change = entries.iter().any(|entry| match entry {
                Entry::Heard(ask) => ask
                    .delivery
                    .as_ref()
                    .is_some_and(|heard| heard.owed.is_some() && heard.settled.0.is_none()),
                Entry::Posted(_) | Entry::Nodded(_) => true,
                _ => false,
            });
            let held = Held {
                _delivery: can_change.then(|| follow(frame.seq)),
                details: Default::default(),
                entries: Rc::new(entries),
                frame: Rc::new(frame),
            };
            self.held.insert(held.frame.seq, held);
        }
    }

    pub(crate) fn retell(&mut self, gist: &Gist) -> bool {
        let Some(held) = self.held.get_mut(&gist.seq) else {
            return false;
        };
        let told: Vec<_> = gist.told.iter().filter_map(Open::read).collect();
        let entries = of_a_frame(&held.frame, &told);
        if entries == *held.entries {
            return false;
        }
        let entries = Rc::new(entries);
        held.entries = entries.clone();
        self.calls(gist.seq, &entries);
        true
    }

    fn calls(&mut self, seq: u64, entries: &[Entry]) {
        for share in [Share::Before, Share::After] {
            let made = shared(entries, share).filter_map(|(_, entry)| match entry {
                Entry::Called(call) => {
                    Some((call.part.call.clone(), (seq, share == Share::Before)))
                }
                _ => None,
            });
            self.made.extend(made);
        }
    }

    pub(crate) fn forget(&mut self, seq: u64) {
        self.held.remove(&seq);
    }

    pub(crate) fn drew(&mut self, drawn: BTreeSet<u64>) {
        self.drawn = drawn;
    }

    /// The first run of the frames drawn that is not held, of a conversation of `count` frames.
    pub(crate) fn missing(&self, count: u64) -> Option<Span> {
        let drawn = self.drawn.range(..=count).copied();
        let mut missing = drawn.filter(|seq| !self.held.contains_key(seq));
        let first = missing.next()?;
        let last = missing.try_fold(first, |last, next| match next == last + 1 {
            true => Ok(next),
            false => Err(last),
        });
        Some((first, last.unwrap_or_else(|last| last)))
    }

    /// Lets go of every frame that is neither drawn nor near what is.
    pub(crate) fn keep(&mut self, near: &BTreeSet<u64>) {
        let drawn = &self.drawn;
        self.held
            .retain(|seq, _| near.contains(seq) || drawn.contains(seq));
    }

    pub(crate) fn clear(&mut self) {
        *self = Frames::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(seq: u64) -> Frame {
        Frame {
            seq,
            height: seq,
            time: seq,
            body: Body::Notice {
                text: String::new(),
            },
        }
    }

    #[test]
    fn what_is_missing_is_asked_for_a_run_at_a_time_and_only_what_is_near_is_kept() {
        let mut frames = Frames::default();
        frames.drew([3, 4, 5, 9, 10].into());
        assert_eq!(frames.missing(20), Some((3, 5)));
        frames.hold(vec![frame(3), frame(4), frame(5)], &[], |_| {
            panic!("no post")
        });
        assert_eq!(frames.missing(20), Some((9, 10)));
        assert_eq!(frames.missing(9), Some((9, 9)));
        assert_eq!(frames.missing(8), None);
        frames.drew([5].into());
        frames.keep(&[4, 6].into());
        let held: Vec<u64> = frames.held.keys().copied().collect();
        assert_eq!(held, [4, 5]);
    }
}
