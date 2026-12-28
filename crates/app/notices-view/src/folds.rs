//! The lines the list is drawn in. The notices of one thing on one day stand in one line, that of the
//! newest still unread, or of the newest once all are read, so that a press opens what its reader has
//! not seen. It says how many more there are, and shows them beneath the newest as it is pressed. What
//! asks for its reader stands on a line of its own.
use std::collections::{BTreeMap, BTreeSet};

use view::methods::HeldNotice;

use crate::words;

/// The notices of one day about one thing.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Fold {
    program: String,
    item: String,
    day: u64,
}

impl Fold {
    pub(crate) fn of(notice: &HeldNotice) -> Option<Self> {
        let (program, item) = notice.thing()?;
        Some(Self {
            program: program.to_owned(),
            item: item.to_owned(),
            day: words::day(notice.at.saturating_mul(1_000)),
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Stands {
    Alone,
    /// For a fold whose newest notice is at `newest`, with `more` besides the one it says.
    Over {
        newest: usize,
        more: usize,
        is_open: bool,
    },
    /// Shown in the fold of the notice at `newest`.
    Beneath {
        newest: usize,
    },
}

#[derive(Clone, Copy)]
pub(crate) struct Line {
    /// Which of the notices it says, the newest first.
    pub(crate) at: usize,
    pub(crate) stands: Stands,
    /// It and all it folds out of sight are read.
    pub(crate) is_read: bool,
}

impl Line {
    /// Which of the notices the line goes by, the same while its fold opens, closes and is read.
    pub(crate) fn named_by(&self) -> usize {
        match self.stands {
            Stands::Over { newest, .. } => newest,
            Stands::Alone | Stands::Beneath { .. } => self.at,
        }
    }
}

/// The lines of `rows`, which come newest first, where the folds of `open` show what they hold.
pub(crate) fn lines(rows: &[HeldNotice], open: &BTreeSet<Fold>) -> Vec<Line> {
    let mut places = BTreeMap::new();
    let mut folds: Vec<Vec<usize>> = Vec::new();
    for (at, notice) in rows.iter().enumerate() {
        let next = folds.len();
        let place = Fold::of(notice).map(|fold| *places.entry(fold).or_insert(next));
        match place.and_then(|place| folds.get_mut(place)) {
            Some(fold) => fold.push(at),
            None => folds.push(vec![at]),
        }
    }
    folds
        .iter()
        .flat_map(|fold| laid(rows, fold, open))
        .collect()
}

fn laid(rows: &[HeldNotice], fold: &[usize], open: &BTreeSet<Fold>) -> Vec<Line> {
    let line = |at: usize, stands: Stands| Line {
        at,
        stands,
        is_read: rows[at].read,
    };
    let &[newest, ref others @ ..] = fold else {
        return Vec::new();
    };
    let more = others.len();
    if more == 0 {
        return vec![line(newest, Stands::Alone)];
    }
    let is_open = Fold::of(&rows[newest]).is_some_and(|fold| open.contains(&fold));
    let over = Stands::Over {
        newest,
        more,
        is_open,
    };
    if !is_open {
        let unread = fold.iter().copied().find(|&at| !rows[at].read);
        return vec![line(unread.unwrap_or(newest), over)];
    }
    let beneath = others
        .iter()
        .map(|&at| line(at, Stands::Beneath { newest }));
    std::iter::once(line(newest, over)).chain(beneath).collect()
}
