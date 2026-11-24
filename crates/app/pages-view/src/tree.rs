//! The pages down the side as a tree: which rows show while pages are folded, where a held page
//! lands on the row it is let go over, and the move that puts it there.
use std::collections::{BTreeMap, BTreeSet};

use pages::PageId;
use view::Point;
use view::design;
use view::methods::Submitted;
use view::prelude::*;

use crate::store::{self, Found};
use crate::{Cx, Pages, words};

/// Where a held page lands on the row it is let go over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    /// Above the row, beside it under the same page.
    Before,
    /// Under the row's page, after the pages already there.
    Inside,
    /// Below the row, beside it under the same page.
    After,
}

/// A page held down in the tree, and the row and spot it lands on once let go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Drag {
    pub(crate) page: PageId,
    pub(crate) onto: Option<(PageId, Spot)>,
}

/// Where a move puts a page: under `parent`, right after `after`, first when none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Destination {
    pub(crate) parent: Option<PageId>,
    pub(crate) after: Option<PageId>,
}

pub(crate) fn spot_at(fraction_down_the_row: f32) -> Spot {
    if fraction_down_the_row < 0.25 {
        return Spot::Before;
    }
    if fraction_down_the_row > 0.75 {
        return Spot::After;
    }
    Spot::Inside
}

pub(crate) fn shown<'a>(found: &'a [Found], unfolded: &BTreeSet<PageId>) -> Vec<&'a Found> {
    let mut folded_at: Option<usize> = None;
    let mut rows = Vec::new();
    for row in found {
        let hidden = folded_at.is_some_and(|depth| row.depth > depth);
        if hidden {
            continue;
        }
        let folds = row.has_children & !unfolded.contains(&row.page);
        folded_at = folds.then_some(row.depth);
        rows.push(row);
    }
    rows
}

pub(crate) fn ancestors(found: &[Found], page: PageId) -> Vec<PageId> {
    let parents: BTreeMap<PageId, Option<PageId>> =
        found.iter().map(|row| (row.page, row.parent)).collect();
    let mut above = Vec::new();
    let mut at = parents.get(&page).copied().flatten();
    while let Some(parent) = at {
        above.push(parent);
        at = parents.get(&parent).copied().flatten();
    }
    above
}

fn under(found: &[Found], parent: Option<PageId>) -> Vec<PageId> {
    found
        .iter()
        .filter(|row| row.parent == parent)
        .map(|row| row.page)
        .collect()
}

fn right_before(pages: &[PageId], page: PageId) -> Option<Option<PageId>> {
    let at = pages.iter().position(|other| *other == page)?;
    Some(at.checked_sub(1).map(|before| pages[before]))
}

pub(crate) fn destination(
    found: &[Found],
    page: PageId,
    onto: PageId,
    spot: Spot,
) -> Option<Destination> {
    let held = found.iter().find(|row| row.page == page)?;
    let target = found.iter().find(|row| row.page == onto)?;
    let under_itself = (onto == page) | ancestors(found, onto).contains(&page);
    if under_itself {
        return None;
    }
    let others = |parent: Option<PageId>| {
        let mut pages = under(found, parent);
        pages.retain(|other| *other != page);
        pages
    };
    let to = match spot {
        Spot::Before => Destination {
            parent: target.parent,
            after: right_before(&others(target.parent), onto)?,
        },
        Spot::Inside => Destination {
            parent: Some(onto),
            after: others(Some(onto)).last().copied(),
        },
        Spot::After => Destination {
            parent: target.parent,
            after: Some(onto),
        },
    };
    let here = Destination {
        parent: held.parent,
        after: right_before(&under(found, held.parent), page)?,
    };
    (to != here).then_some(to)
}

impl Pages {
    pub(crate) fn searching(&self) -> bool {
        !self.search.text().trim().is_empty()
    }

    pub(crate) fn fold(&mut self, page: PageId, cx: Cx) {
        let was_open = self.unfolded.remove(&page);
        if !was_open {
            self.unfolded.insert(page);
        }
        cx.notify();
    }

    pub(crate) fn unfold_to(&mut self, page: PageId) {
        self.unfolding = Some(page);
        self.unfold_pending();
    }

    pub(crate) fn unfold_pending(&mut self) {
        let Some(page) = self.unfolding else {
            return;
        };
        if self.place_of(page).is_none() {
            return;
        }
        let above = ancestors(&self.found(), page);
        self.unfolded.extend(above);
        self.unfolding = None;
    }

    fn place_of(&self, page: PageId) -> Option<&[Found]> {
        [&self.shared, &self.mine]
            .into_iter()
            .filter_map(|tree| tree.ready())
            .find(|found| found.iter().any(|row| row.page == page))
            .map(Vec::as_slice)
    }

    fn row_at(&self, at: Point<Pixels>, drawn: &[PageId]) -> Option<(PageId, Spot)> {
        drawn.iter().find_map(|page| {
            let bounds = self.drawn_rows.get(page)?;
            if !bounds.contains(&at) {
                return None;
            }
            let down: f32 = (at.y - bounds.origin.y).into();
            let tall: f32 = bounds.size.height.into();
            Some((*page, spot_at(down / tall)))
        })
    }

    pub(crate) fn hold_row(&mut self, at: Point<Pixels>, drawn: &[PageId]) {
        if self.searching() {
            return;
        }
        self.drag = self
            .row_at(at, drawn)
            .map(|(page, _)| Drag { page, onto: None });
    }

    pub(crate) fn drag_row(&mut self, at: Point<Pixels>, drawn: &[PageId], cx: Cx) {
        let Some(page) = self.drag.as_ref().map(|drag| drag.page) else {
            return;
        };
        let Some((over, spot)) = self.row_at(at, drawn) else {
            return;
        };
        let lands = self
            .place_of(page)
            .and_then(|found| destination(found, page, over, spot))
            .is_some();
        let onto = lands.then_some((over, spot));
        if let Some(drag) = self.drag.as_mut().filter(|drag| drag.onto != onto) {
            drag.onto = onto;
            cx.notify();
        }
    }

    pub(crate) fn drop_row(&mut self, cx: Cx) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        cx.notify();
        let Some((over, spot)) = drag.onto else {
            return;
        };
        let to = self
            .place_of(drag.page)
            .and_then(|found| destination(found, drag.page, over, spot));
        if let Some(to) = to {
            self.move_page(drag.page, to, cx);
        }
    }

    pub(crate) fn put_down(&mut self, cx: Cx) {
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn landing(&self, page: PageId) -> Option<Spot> {
        let (over, spot) = self.drag.as_ref()?.onto?;
        (over == page).then_some(spot)
    }

    pub(crate) fn drawn_row(&mut self, page: PageId, bounds: Bounds<Pixels>) {
        self.drawn_rows.insert(page, bounds);
    }

    fn move_page(&mut self, page: PageId, to: Destination, cx: Cx) {
        if let Some(parent) = to.parent {
            self.unfolded.insert(parent);
        }
        let moved = store::move_page(cx.host(), page, to.parent, to.after);
        cx.land(moved, |view, moved, cx| {
            match moved {
                Ok(Submitted::Applied { .. }) => view.read_tree(cx),
                Ok(Submitted::Refused { refusal, .. }) => {
                    view.note = Some(design::sentence(&refusal));
                }
                Ok(Submitted::InDoubt { .. }) => view.note = Some(words::MOVE_IN_DOUBT.into()),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use view::prelude::Loadable;

    use super::{Destination, Spot, destination, shown, spot_at};
    use crate::Pages;
    use crate::store::{Found, in_reading_order};

    fn found(page: u64, parent: Option<u64>, depth: usize, has_children: bool) -> Found {
        Found {
            page,
            parent,
            depth,
            title: format!("page {page}"),
            has_children,
        }
    }

    fn tree() -> Vec<Found> {
        vec![
            found(1, None, 0, true),
            found(2, Some(1), 1, true),
            found(3, Some(2), 2, false),
            found(4, None, 0, false),
        ]
    }

    fn pages(rows: Vec<&Found>) -> Vec<u64> {
        rows.into_iter().map(|row| row.page).collect()
    }

    #[test]
    fn a_folded_page_hides_every_page_under_it() {
        let tree = tree();
        assert_eq!(pages(shown(&tree, &BTreeSet::new())), [1, 4]);
        assert_eq!(pages(shown(&tree, &BTreeSet::from([1]))), [1, 2, 4]);
        assert_eq!(pages(shown(&tree, &BTreeSet::from([1, 2]))), [1, 2, 3, 4]);
        assert_eq!(pages(shown(&tree, &BTreeSet::from([2]))), [1, 4]);
    }

    #[test]
    fn an_opened_page_unfolds_its_ancestors_once_and_a_later_fold_holds() {
        let mut view = Pages::default();
        view.unfold_to(3);
        assert_eq!(view.unfolded, BTreeSet::new());
        view.shared = Loadable::Ready(tree());
        view.unfold_pending();
        assert_eq!(view.unfolded, BTreeSet::from([1, 2]));
        view.unfolded.remove(&1);
        view.unfold_pending();
        assert_eq!(view.unfolded, BTreeSet::from([2]));
    }

    #[test]
    fn a_row_takes_a_page_above_it_inside_it_or_below_it() {
        assert_eq!(spot_at(0.1), Spot::Before);
        assert_eq!(spot_at(0.5), Spot::Inside);
        assert_eq!(spot_at(0.9), Spot::After);
    }

    #[test]
    fn a_drop_names_the_parent_and_the_page_it_goes_after() {
        let tree = tree();
        let to = |parent, after| Some(Destination { parent, after });
        assert_eq!(destination(&tree, 2, 1, Spot::Before), to(None, None));
        assert_eq!(destination(&tree, 2, 1, Spot::After), to(None, Some(1)));
        assert_eq!(destination(&tree, 4, 1, Spot::Inside), to(Some(1), Some(2)));
        assert_eq!(destination(&tree, 4, 3, Spot::Before), to(Some(2), None));
        assert_eq!(destination(&tree, 1, 4, Spot::After), to(None, Some(4)));
    }

    #[test]
    fn a_drop_under_itself_or_where_the_page_already_is_sends_nothing() {
        let tree = tree();
        assert_eq!(destination(&tree, 1, 1, Spot::Inside), None);
        assert_eq!(destination(&tree, 1, 3, Spot::Inside), None);
        assert_eq!(destination(&tree, 1, 2, Spot::After), None);
        assert_eq!(destination(&tree, 4, 1, Spot::After), None);
        assert_eq!(destination(&tree, 2, 1, Spot::Inside), None);
        assert_eq!(destination(&tree, 4, 9, Spot::After), None);
    }

    #[test]
    fn the_tree_read_names_each_page_s_parent_and_whether_pages_sit_under_it() {
        let listed = |id, parent| pages::Listed {
            page: pages::Page {
                id,
                place: pages::Place::Shared,
                parent,
                by: 15,
                made: 1,
                seq: 0,
            },
            title: String::new(),
        };
        let read = in_reading_order(vec![
            listed(1, None),
            listed(4, None),
            listed(2, Some(1)),
            listed(3, Some(2)),
            listed(5, Some(99)),
        ]);
        let rows: Vec<(u64, Option<u64>, usize, bool)> = read
            .into_iter()
            .map(|row| (row.page, row.parent, row.depth, row.has_children))
            .collect();
        assert_eq!(
            rows,
            [
                (1, None, 0, true),
                (2, Some(1), 1, true),
                (3, Some(2), 2, false),
                (4, None, 0, false),
                (5, None, 0, false)
            ]
        );
    }
}
