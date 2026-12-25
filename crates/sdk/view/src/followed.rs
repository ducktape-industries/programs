//! Tells a list which of its rows came and which went since it was last laid, run by run, so the
//! rows on screen stay where they stand and none that stays is taken for a new one.
use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;

use crate::{ListOffset, ListState, px};

impl ListState {
    pub fn follow<K: Eq + Hash>(&self, held: &[K], now: &[K]) {
        for (gone, came) in edits(held, now).into_iter().rev() {
            self.splice(gone, came);
        }
    }

    pub fn follow_from_top<K: Eq + Hash>(&self, held: &[K], now: &[K]) {
        let top = self.logical_scroll_top();
        let is_at_top = (top.item_ix == 0) & (top.offset_in_item == px(0.));
        self.follow(held, now);
        if is_at_top & (held.first() != now.first()) {
            self.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.),
            });
        }
    }
}

type Edits = Vec<(Range<usize>, usize)>;

fn edits<K: Eq + Hash>(held: &[K], now: &[K]) -> Edits {
    let mut edits = Vec::new();
    between((held, now), 0, &mut edits);
    edits
}

fn alike<'a, K: Eq + 'a>(
    held: impl Iterator<Item = &'a K>,
    now: impl Iterator<Item = &'a K>,
) -> usize {
    held.zip(now).take_while(|(held, now)| held == now).count()
}

fn between<K: Eq + Hash>((held, now): (&[K], &[K]), at: usize, edits: &mut Edits) {
    let above = alike(held.iter(), now.iter());
    let (held, now) = (&held[above..], &now[above..]);
    let below = alike(held.iter().rev(), now.iter().rev());
    let (held, now) = (&held[..held.len() - below], &now[..now.len() - below]);
    let at = at + above;
    if held.len() + now.len() == 0 {
        return;
    }
    let Some((from, to, run)) = longest_run(held, now) else {
        edits.push((at..at + held.len(), now.len()));
        return;
    };
    between((&held[..from], &now[..to]), at, edits);
    let (held, now) = (&held[from + run..], &now[to + run..]);
    between((held, now), at + from + run, edits);
}

fn longest_run<K: Eq + Hash>(held: &[K], now: &[K]) -> Option<(usize, usize, usize)> {
    let places: HashMap<&K, usize> = held.iter().zip(0..).collect();
    let mut longest: Option<(usize, usize, usize)> = None;
    let mut to = 0;
    while to < now.len() {
        let Some(&from) = places.get(&now[to]) else {
            to += 1;
            continue;
        };
        let run = alike(held[from..].iter(), now[to..].iter());
        if longest.is_none_or(|(_, _, most)| run > most) {
            longest = Some((from, to, run));
        }
        to += run;
    }
    longest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ListAlignment;

    fn edits_of(held: &str, now: &str) -> Edits {
        let rows = |rows: &str| rows.chars().collect::<Vec<char>>();
        edits(&rows(held), &rows(now))
    }

    #[test]
    fn rows_that_come_and_go_apart_are_told_apart_and_leave_those_between_alone() {
        assert_eq!(edits_of("abcdef", "abcdef"), Edits::new());
        assert_eq!(edits_of("", "abc"), [(0..0, 3)]);
        assert_eq!(edits_of("abc", ""), [(0..3, 0)]);
        assert_eq!(edits_of("abcdef", "acdefg"), [(1..2, 0), (6..6, 1)]);
        assert_eq!(edits_of("abc", "xyz"), [(0..3, 3)]);
    }

    #[test]
    fn a_row_that_moves_leaves_and_comes_in_and_takes_no_other_with_it() {
        assert_eq!(edits_of("abcdef", "eabcdf"), [(0..0, 1), (4..5, 0)]);
        assert_eq!(edits_of("abcdef", "bcdaef"), [(0..1, 0), (4..4, 1)]);
    }

    fn a_list_of(rows: usize) -> ListState {
        ListState::new(rows, ListAlignment::Top, px(0.))
    }

    fn stands_at(list: &ListState) -> (usize, f32) {
        let top = list.logical_scroll_top();
        (top.item_ix, top.offset_in_item.into())
    }

    fn scrolled_to(list: &ListState, item_ix: usize, offset: f32) {
        list.scroll_to(ListOffset {
            item_ix,
            offset_in_item: px(offset),
        });
    }

    #[test]
    fn who_reads_from_the_very_top_sees_what_comes_in_there_and_who_reads_on_stays() {
        let (held, now) = (['a', 'b', 'c'], ['x', 'a', 'b', 'c']);
        for (at, offset, stands) in [(0, 0., (0, 0.)), (0, 8., (1, 8.)), (2, 0., (3, 0.))] {
            let list = a_list_of(held.len());
            scrolled_to(&list, at, offset);
            list.follow_from_top(&held, &now);
            assert_eq!(stands_at(&list), stands);
            assert_eq!(list.item_count(), now.len());
        }
        let history = a_list_of(held.len());
        scrolled_to(&history, 0, 0.);
        history.follow(&held, &now);
        assert_eq!(stands_at(&history), (1, 0.), "a page above moves nobody");
    }
}
