//! The pages down the side as a tree: which rows show while pages are folded, where a carried page
//! lands on the row it is over, and the filing that puts it there (`filed.rs`).
use std::collections::{BTreeMap, BTreeSet};

use pages_contract::PageId;
use view::design::{Carries, Carrying, Lands, LetGo};
use view::prelude::*;

use crate::store::Found;
use crate::{Cx, Pages};

/// Where a move puts a page: under `parent`, right after `after`, first when none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Destination {
    pub(crate) parent: Option<PageId>,
    pub(crate) after: Option<PageId>,
}

const ANYWHERE_AT_THE_TOP: Destination = Destination {
    parent: None,
    after: None,
};

fn lands_at(share_down: f32) -> Lands {
    if share_down < 0.25 {
        return Lands::Above;
    }
    if share_down > 0.75 {
        return Lands::Below;
    }
    Lands::Inside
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
    lands: Lands,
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
    let to = match lands {
        Lands::Above => Destination {
            parent: target.parent,
            after: right_before(&others(target.parent), onto)?,
        },
        Lands::Inside => Destination {
            parent: Some(onto),
            after: others(Some(onto)).last().copied(),
        },
        Lands::Below => Destination {
            parent: target.parent,
            after: Some(onto),
        },
    };
    let top_already = to.parent.is_none() & held.parent.is_none();
    if top_already {
        return None;
    }
    let here = Destination {
        parent: held.parent,
        after: right_before(&under(found, held.parent), page)?,
    };
    (to != here).then_some(to)
}

impl Pages {
    pub(crate) fn fold(&mut self, page: PageId, cx: Cx) {
        let was_open = self.unfolded.remove(&page);
        if !was_open {
            self.unfolded.insert(page);
        }
        self.carrying.rest();
        self.settle_orders(cx);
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
}

impl Carries for Pages {
    type Row = PageId;

    fn carrying(&self) -> &Carrying<PageId> {
        &self.carrying
    }

    fn carrying_mut(&mut self) -> &mut Carrying<PageId> {
        &mut self.carrying
    }

    fn carries(&self, page: &PageId) -> bool {
        self.place_of(*page).is_some()
    }

    fn lands(&self, page: &PageId, over: &PageId, share_down: f32) -> Option<(PageId, Lands)> {
        let lands = lands_at(share_down);
        let found = self.place_of(*page)?;
        destination(found, *page, *over, lands).map(|_| (*over, lands))
    }

    fn is_a_new_place(
        &self,
        page: &PageId,
        was: Option<&(PageId, Lands)>,
        to: &(PageId, Lands),
    ) -> bool {
        let place = |(over, lands): &(PageId, Lands)| {
            let to = destination(self.place_of(*page)?, *page, *over, *lands)?;
            let at_the_top = to.parent.is_none();
            Some(match at_the_top {
                true => ANYWHERE_AT_THE_TOP,
                false => to,
            })
        };
        let to = place(to);
        to.is_some() & (to != was.and_then(place))
    }

    fn let_go(&mut self, carried: LetGo<PageId>, _: &mut Window, cx: Cx) {
        let to = (self.place_of(carried.row))
            .and_then(|found| destination(found, carried.row, carried.over, carried.lands));
        if let Some(to) = to {
            self.file_at(carried.row, to, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use view::prelude::Loadable;

    use super::{Destination, Lands, destination, lands_at, shown};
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
        assert_eq!(lands_at(0.1), Lands::Above);
        assert_eq!(lands_at(0.5), Lands::Inside);
        assert_eq!(lands_at(0.9), Lands::Below);
    }

    #[test]
    fn a_drop_names_the_parent_and_the_page_it_goes_after() {
        let tree = tree();
        let to = |parent, after| Some(Destination { parent, after });
        assert_eq!(destination(&tree, 2, 1, Lands::Above), to(None, None));
        assert_eq!(destination(&tree, 2, 1, Lands::Below), to(None, Some(1)));
        assert_eq!(
            destination(&tree, 4, 1, Lands::Inside),
            to(Some(1), Some(2))
        );
        assert_eq!(destination(&tree, 4, 3, Lands::Above), to(Some(2), None));
    }

    #[test]
    fn a_drop_under_itself_or_where_the_page_already_is_sends_nothing() {
        let tree = tree();
        assert_eq!(destination(&tree, 1, 1, Lands::Inside), None);
        assert_eq!(destination(&tree, 1, 3, Lands::Inside), None);
        assert_eq!(destination(&tree, 1, 2, Lands::Below), None);
        assert_eq!(destination(&tree, 4, 1, Lands::Below), None);
        assert_eq!(destination(&tree, 2, 1, Lands::Inside), None);
        assert_eq!(destination(&tree, 4, 9, Lands::Below), None);
        assert_eq!(
            destination(&tree, 1, 4, Lands::Below),
            None,
            "the top stands in id order: a page there is filed under no page and moves nowhere"
        );
    }

    #[test]
    fn the_tree_read_names_each_page_s_workspace_parent_and_order_and_whether_pages_sit_under_it() {
        let titled = |page| pages::Titled {
            page,
            title: String::new(),
        };
        let parents = std::collections::BTreeMap::from([(2, 1), (3, 2), (5, 99), (6, 1)]);
        let titled: Vec<_> = [1, 2, 3, 4, 5, 6].into_iter().map(titled).collect();
        let read = in_reading_order(
            &titled,
            |page| parents.get(&page).copied(),
            |page| (page == 1).then(|| vec![6, 2]),
        );
        let rows: Vec<(u64, Option<u64>, usize, bool)> = read
            .into_iter()
            .map(|row| (row.page, row.parent, row.depth, row.has_children))
            .collect();
        assert_eq!(
            rows,
            [
                (1, None, 0, true),
                (6, Some(1), 1, false),
                (2, Some(1), 1, true),
                (3, Some(2), 2, false),
                (4, None, 0, false),
                (5, None, 0, false)
            ]
        );
    }
}
