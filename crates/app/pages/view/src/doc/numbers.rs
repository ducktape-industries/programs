//! The numbers of a page's lists as a reader changes it: a list that counts up one by one goes on
//! counting, and one its writer numbered otherwise keeps the numbers it was given.
use std::collections::BTreeMap;

use pages_contract::BlockId;

use super::{Doc, Row};
use crate::block::{Kind, Shape};

/// One item of a list: its block and its number.
type Item = (BlockId, u32);

/// The numbered items that stand right under one another. Items that stand deeper are inside it.
type List = Vec<Item>;

/// The lists of one depth in their order, parted by blocks that are no items of theirs. An item that
/// stands less deep ends it: what is inside the next one is a strand of its own.
pub(super) type Strand = Vec<List>;

pub(super) fn strands(rows: &[Row]) -> Vec<Strand> {
    let mut found = Vec::new();
    let mut open: Vec<(u8, Strand)> = Vec::new();
    for row in rows {
        found.extend(strands(&row.children));
        let kind = &row.block.kind;
        let is_open = |at: u8| !kind.is_list() | (at <= kind.indent());
        let kept = open.iter().take_while(|(at, _)| is_open(*at)).count();
        found.extend(open.drain(kept..).map(|(_, strand)| strand));
        if let Kind::Numbered { indent, number } = *kind {
            let item = (row.id, number);
            let lists = open.last_mut().filter(|(at, _)| *at == indent);
            match lists.and_then(|(_, strand)| strand.last_mut()) {
                Some(list) => list.push(item),
                None => open.push((indent, vec![vec![item]])),
            }
            continue;
        }
        for (at, strand) in &mut open {
            let is_parted = !kind.is_list() | (*at == kind.indent());
            let holds_items = strand.last().is_some_and(|list| !list.is_empty());
            if is_parted & holds_items {
                strand.push(List::new());
            }
        }
    }
    found.extend(open.into_iter().map(|(_, strand)| strand));
    found
}

fn counts_up(list: &[Item]) -> bool {
    let mut pairs = list.windows(2);
    pairs.all(|pair| pair[1].1 == after(pair[0].1))
}

fn after(number: u32) -> u32 {
    number.saturating_add(1)
}

/// Items that are counted together: a list, with those after it in its strand that went on from its
/// last number, or the items a change brought in at one place, which stood in no strand. After the
/// change a list is of the series whose list's top stands in it, else of its first item that stood.
struct Series {
    strand: Option<usize>,
    first: u32,
    counts: bool,
}

/// What an item was before the change: the series it is of, whether that one begins with it, and
/// whether a list does.
#[derive(Clone, Copy)]
struct Place {
    series: usize,
    is_first: bool,
    is_on_top: bool,
}

#[derive(Default)]
struct Count {
    all: Vec<Series>,
    places: BTreeMap<BlockId, Place>,
}

impl Count {
    fn from(were: &[Strand]) -> Self {
        let mut count = Count::default();
        for (strand, lists) in were.iter().enumerate() {
            let mut above = None;
            for list in lists {
                above = count.takes(Some(strand), above, list);
            }
        }
        count
    }

    fn takes(
        &mut self,
        strand: Option<usize>,
        above: Option<(usize, u32)>,
        list: &[Item],
    ) -> Option<(usize, u32)> {
        let Some(((_, first), (_, last))) = list.first().zip(list.last()) else {
            return above;
        };
        let goes_on = above.filter(|(_, number)| after(*number) == *first);
        let series = goes_on.map_or(self.all.len(), |(series, _)| series);
        if goes_on.is_none() {
            self.all.push(Series {
                strand,
                first: *first,
                counts: true,
            });
        }
        self.all[series].counts &= counts_up(list);
        for (at, (id, _)) in list.iter().enumerate() {
            let is_on_top = at == 0;
            let place = Place {
                series,
                is_first: is_on_top & goes_on.is_none(),
                is_on_top,
            };
            self.places.insert(*id, place);
        }
        Some((series, *last))
    }

    fn takes_the_new(&mut self, list: &[Item]) {
        let stood: Vec<_> = (list.iter())
            .map(|(id, _)| self.places.contains_key(id))
            .collect();
        let mut at = 0;
        for same in stood.chunk_by(|one, next| one == next) {
            let items = &list[at..at + same.len()];
            at += same.len();
            if !same[0] {
                self.takes(None, None, items);
            }
        }
    }

    fn series_of(&self, list: &[Item]) -> Option<usize> {
        let places: Vec<_> = list.iter().map(|(id, _)| self.places[id]).collect();
        let strand = |place: &Place| self.all[place.series].strand;
        let mut that_stood = places.iter().filter(|place| strand(place).is_some());
        let first = that_stood.next().or(places.first())?;
        let mut tops = places.iter().filter(|place| place.is_on_top);
        let top = tops.find(|place| strand(place) == strand(first));
        Some(top.unwrap_or(first).series)
    }

    fn numbers(&self, list: &[Item], given: &mut BTreeMap<usize, u32>) -> List {
        let Some(mut its) = self.series_of(list) else {
            return List::new();
        };
        let mut next = (given.get(&its)).map_or(self.all[its].first, |last| after(*last));
        let mut numbered = List::new();
        for (at, (id, held)) in list.iter().enumerate() {
            let place = self.places[id];
            let series = &self.all[place.series];
            let mut below = list[at..].iter();
            let begins_at_its_own = place.is_first & (series.first != 1);
            let another_begins = begins_at_its_own
                && series.strand.is_some()
                && !below.any(|(id, _)| self.places[id].series == its);
            if another_begins {
                its = place.series;
                next = series.first;
            }
            let number = match series.counts {
                true => next,
                false => *held,
            };
            if series.counts | (place.series == its) {
                next = after(number);
                given.insert(its, number);
            }
            numbered.push((*id, number));
        }
        numbered
    }
}

impl Doc {
    pub(crate) fn count_on(&mut self) {
        let Some(were) = self.lists_before_the_change.take() else {
            return;
        };
        let mut count = Count::from(&were);
        for strand in strands(&self.rows) {
            let mut given = BTreeMap::new();
            for list in strand {
                count.takes_the_new(&list);
                let numbered = count.numbers(&list, &mut given);
                let changed = numbered.iter().zip(&list).filter(|(now, held)| now != held);
                for ((id, number), _) in changed {
                    self.numbered(*id, *number);
                }
            }
        }
    }

    fn numbered(&mut self, id: BlockId, now: u32) {
        let row = self.row_mut(id);
        if let Some(Kind::Numbered { number, .. }) = row.map(|row| &mut row.block.kind) {
            *number = now;
        }
    }
}
