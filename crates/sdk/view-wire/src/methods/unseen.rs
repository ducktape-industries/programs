//! Which posts of a conversation nobody looked at, among those that how far it is read has passed:
//! the shape of it ([`Unseen`]) and the stretches it is written in ([`Spans`]), which the app and a
//! view join and take from alike.
use serde::{Deserialize, Serialize};

/// The posts at or below a [`ReadPlace`](super::ReadPlace)'s positions that nobody looked at: those of
/// the timeline, those of each thread named here, and those of every thread that is not.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unseen {
    pub timeline: Spans,
    pub threads: Vec<(u64, Spans)>,
    pub elsewhere: Spans,
}

impl Unseen {
    /// Every post through `to`, of the timeline and of every thread: how a place is told that was
    /// passed without a look at it.
    pub fn through(to: u64) -> Self {
        Self {
            timeline: Spans::of(1, to),
            threads: Vec::new(),
            elsewhere: Spans::of(1, to),
        }
    }

    pub fn is_empty(&self) -> bool {
        let mut threads = self.threads.iter();
        let in_a_thread = threads.any(|(_, unseen)| !unseen.is_empty());
        self.timeline.is_empty() && self.elsewhere.is_empty() && !in_a_thread
    }

    /// Those of one thread, or of the timeline.
    pub fn of(&self, thread: Option<u64>) -> &Spans {
        let Some(root) = thread else {
            return &self.timeline;
        };
        let named = self.threads.iter().find(|(named, _)| *named == root);
        named.map_or(&self.elsewhere, |(_, unseen)| unseen)
    }
}

/// Stretches of post numbers, each by its first and its last, in order and with a gap between any two.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<(u64, u64)>", into = "Vec<(u64, u64)>")]
pub struct Spans(Vec<(u64, u64)>);

impl From<Vec<(u64, u64)>> for Spans {
    fn from(mut spans: Vec<(u64, u64)>) -> Self {
        spans.retain(|(first, last)| first <= last);
        spans.sort_unstable();
        let mut apart: Vec<(u64, u64)> = Vec::new();
        for (first, last) in spans {
            match apart.last_mut() {
                Some((_, end)) if first <= end.saturating_add(1) => *end = last.max(*end),
                _ => apart.push((first, last)),
            }
        }
        Self(apart)
    }
}

impl From<Spans> for Vec<(u64, u64)> {
    fn from(spans: Spans) -> Self {
        spans.0
    }
}

impl Spans {
    /// `first` through `last`, both included; none where `last` is before it.
    pub fn of(first: u64, last: u64) -> Self {
        Self::from(vec![(first, last)])
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.0.iter().copied()
    }

    pub fn holds(&self, seq: u64) -> bool {
        let after = self.0.partition_point(|(first, _)| *first <= seq);
        (after.checked_sub(1)).is_some_and(|at| seq <= self.0[at].1)
    }

    /// What either holds.
    pub fn and(&self, other: &Self) -> Self {
        Self::from([&self.0[..], &other.0[..]].concat())
    }

    /// What this holds and `other` does not.
    pub fn except(&self, other: &Self) -> Self {
        let mut taken = other.iter().peekable();
        let mut left = Vec::new();
        for (first, last) in self.iter() {
            while taken.next_if(|(_, end)| *end < first).is_some() {}
            let mut rest = Some(first);
            while let (Some(first), Some(&(start, end))) = (rest, taken.peek()) {
                if last < start {
                    break;
                }
                if first < start {
                    left.push((first, start - 1));
                }
                rest = end.checked_add(1).filter(|next| *next <= last);
                if end <= last {
                    taken.next();
                }
            }
            left.extend(rest.map(|first| (first, last)));
        }
        Self(left)
    }

    /// What both hold.
    pub fn both(&self, other: &Self) -> Self {
        self.except(&self.except(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(spans: &Spans) -> Vec<u64> {
        spans
            .iter()
            .flat_map(|(first, last)| first..=last)
            .collect()
    }

    /// Every set of the numbers 0 to 5, as spans.
    fn every_set() -> impl Iterator<Item = (Vec<u64>, Spans)> {
        (0..1u64 << 6).map(|bits| {
            let held: Vec<u64> = (0..6).filter(|seq| bits & (1 << seq) != 0).collect();
            let spans = held
                .iter()
                .rev()
                .map(|seq| (*seq, *seq))
                .collect::<Vec<_>>();
            (held, spans.into())
        })
    }

    #[test]
    fn spans_join_and_part_as_the_numbers_they_hold_do() {
        for (ours, one) in every_set() {
            assert_eq!(numbers(&one), ours);
            let apart = one.iter().zip(one.iter().skip(1));
            assert!(apart.into_iter().all(|(one, next)| one.1 + 1 < next.0));
            for (theirs, other) in every_set() {
                let held = |by: &dyn Fn(&u64) -> bool| (0..6).filter(by).collect::<Vec<u64>>();
                let (has, had) = (
                    |seq: &u64| ours.contains(seq),
                    |seq: &u64| theirs.contains(seq),
                );
                assert_eq!(numbers(&one.and(&other)), held(&|seq| has(seq) | had(seq)));
                assert_eq!(numbers(&one.both(&other)), held(&|seq| has(seq) & had(seq)));
                assert_eq!(
                    numbers(&one.except(&other)),
                    held(&|seq| has(seq) & !had(seq))
                );
                assert!((0..6).all(|seq| one.holds(seq) == has(&seq)));
            }
        }
    }

    #[test]
    fn a_span_may_reach_the_last_number_there_is() {
        let all = Spans::of(1, u64::MAX);
        assert_eq!(all.except(&Spans::of(5, u64::MAX)), Spans::of(1, 4));
        assert_eq!(all.except(&all), Spans::default());
        assert_eq!(all.and(&Spans::of(0, 0)), Spans::of(0, u64::MAX));
        assert!(all.holds(u64::MAX));
        assert!(Spans::of(3, 2).is_empty());
    }
}
