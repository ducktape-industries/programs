//! The rows a list opened with and each one's turn among them, so a list draws itself down once as
//! it opens and a row scrolled to later stands drawn.
use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::App;
use crate::context::Render;

/// Which list was drawn last and the turns of the rows on screen since it opened.
pub struct Opening<List>(RefCell<Opened<List>>);

struct Opened<List> {
    list: Option<List>,
    began: Option<u64>,
    drawn: u64,
    before: BTreeMap<usize, usize>,
    now: BTreeMap<usize, usize>,
}

impl<List> Default for Opening<List> {
    fn default() -> Self {
        Self(RefCell::new(Opened {
            list: None,
            began: None,
            drawn: 0,
            before: BTreeMap::new(),
            now: BTreeMap::new(),
        }))
    }
}

impl<List: Clone + PartialEq> Opening<List> {
    pub fn turn(&self, list: &List, row: usize, cx: &App) -> Option<usize> {
        self.turn_in(cx.render_now(), list, row)
    }

    fn turn_in(&self, render: impl Into<Render>, list: &List, row: usize) -> Option<usize> {
        let render = render.into();
        let mut opened = self.0.borrow_mut();
        if opened.drawn != render.at {
            let stood = render.follows(opened.drawn) && (opened.list.as_ref() == Some(list));
            opened.before = std::mem::take(&mut opened.now);
            opened.drawn = render.at;
            if !stood {
                opened.before.clear();
                opened.began = (!render.still).then_some(render.at);
                opened.list = Some(list.clone());
            }
        }
        let next = opened.now.len();
        let turn = match opened.began == Some(render.at) {
            true => Some(*opened.now.entry(row).or_insert(next)),
            false => opened.before.get(&row).copied(),
        };
        opened.now.extend(turn.map(|turn| (row, turn)));
        turn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_opens_row_after_row_and_a_row_scrolled_to_stands_drawn() {
        let opening = Opening::default();
        let turns =
            |render: u64, list: &'static str, rows: std::ops::Range<usize>| -> Vec<Option<usize>> {
                rows.map(|row| opening.turn_in(render, &list, row))
                    .collect()
            };
        assert_eq!(turns(4, "main", 0..3), [Some(0), Some(1), Some(2)]);
        assert_eq!(turns(5, "main", 1..4), [Some(1), Some(2), None]);
        assert_eq!(turns(6, "main", 0..2), [None, Some(1)]);
        assert_eq!(turns(7, "dev", 0..2), [Some(0), Some(1)]);
        assert_eq!(
            turns(9, "dev", 0..1),
            [Some(0)],
            "render 8 drew no list, so it opens again"
        );
    }
}
