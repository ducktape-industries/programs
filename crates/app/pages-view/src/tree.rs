//! The pages down the side as a tree: which rows show while pages are folded, where a carried page
//! lands on the row it is over, and the filing that puts it there (`filed.rs`).
use std::collections::{BTreeMap, BTreeSet, HashSet};

use hierarchy_contract::Step;
use pages_contract::PageId;
use view::design::{self, Carries, Carrying, Lands, LetGo};
use view::prelude::*;

use crate::filed::{address, page_of};
use crate::places::LevelAt;
use crate::{Cx, Pages, words};

/// One page down the side: the page it sits under, how deep, its title and whether it unfolds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) page: PageId,
    pub(crate) parent: Option<PageId>,
    pub(crate) depth: usize,
    pub(crate) title: String,
    pub(crate) has_children: bool,
}

/// One line down the side: a page, or the rest of the level above it, with why it was not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    Page(Found),
    More {
        under: Option<PageId>,
        depth: usize,
        refused: Option<String>,
        is_reading: bool,
    },
}

impl Line {
    pub(crate) fn pick(&self, mine: bool) -> Pick {
        match self {
            Line::Page(found) => Pick::Page(found.page),
            Line::More { under, .. } => Pick::More {
                mine,
                under: *under,
            },
        }
    }
}

/// A line the keys are on: a page, or the press that reads the rest of a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    Page(PageId),
    More { mine: bool, under: Option<PageId> },
}

/// Where among the pages under one a move puts a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Beside {
    Before(PageId),
    After(PageId),
    Last,
}

/// Where a move puts a page: under `parent`, at the top when none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Destination {
    pub(crate) parent: Option<PageId>,
    pub(crate) beside: Beside,
}

/// The place a carried page would stand in: the page it goes under, and the line right after it.
#[derive(PartialEq, Eq)]
pub enum Place {
    Top,
    Under(PageId, Option<Option<PageId>>),
}

impl Place {
    fn of(lines: &[Line], held: PageId, to: Destination) -> Place {
        let Some(parent) = to.parent else {
            return Place::Top;
        };
        let next = match to.beside {
            Beside::Before(next) => Some(Some(next)),
            Beside::After(last) => (level(lines, to.parent))
                .filter(|on| *on != Some(held))
                .skip_while(|on| *on != Some(last))
                .nth(1),
            Beside::Last => None,
        };
        Place::Under(parent, next)
    }
}

fn lands_at(share_down: f32) -> Lands {
    if share_down < 0.25 {
        return Lands::Above;
    }
    if share_down > 0.75 {
        return Lands::Below;
    }
    Lands::Inside
}

fn pages(lines: &[Line]) -> impl Iterator<Item = &Found> {
    lines.iter().filter_map(|line| match line {
        Line::Page(found) => Some(found),
        Line::More { .. } => None,
    })
}

fn ancestors(lines: &[Line], page: PageId) -> Vec<PageId> {
    let parents: BTreeMap<PageId, Option<PageId>> =
        pages(lines).map(|row| (row.page, row.parent)).collect();
    let mut above = Vec::new();
    let mut at = parents.get(&page).copied().flatten();
    while let Some(parent) = at {
        above.push(parent);
        at = parents.get(&parent).copied().flatten();
    }
    above
}

fn level(lines: &[Line], parent: Option<PageId>) -> impl Iterator<Item = Option<PageId>> {
    lines.iter().filter_map(move |line| match line {
        Line::Page(found) => (found.parent == parent).then_some(Some(found.page)),
        Line::More { under, .. } => (*under == parent).then_some(None),
    })
}

fn next_after(lines: &[Line], page: &Found) -> Option<Option<PageId>> {
    let mut on = level(lines, page.parent).skip_while(|on| *on != Some(page.page));
    on.nth(1)
}

pub(crate) fn destination(
    lines: &[Line],
    page: PageId,
    onto: PageId,
    lands: Lands,
) -> Option<Destination> {
    let held = pages(lines).find(|row| row.page == page)?;
    let target = pages(lines).find(|row| row.page == onto)?;
    let under_itself = (onto == page) | ancestors(lines, onto).contains(&page);
    if under_itself {
        return None;
    }
    let to = match lands {
        Lands::Above => Destination {
            parent: target.parent,
            beside: Beside::Before(onto),
        },
        Lands::Inside => Destination {
            parent: Some(onto),
            beside: Beside::Last,
        },
        Lands::Below => Destination {
            parent: target.parent,
            beside: Beside::After(onto),
        },
    };
    let is_there = (to.parent == held.parent)
        & match (to.parent, to.beside) {
            (None, _) => true,
            (_, Beside::Before(_)) => next_after(lines, held) == Some(Some(onto)),
            (_, Beside::After(_)) => next_after(lines, target) == Some(Some(page)),
            (_, Beside::Last) => next_after(lines, held).is_none(),
        };
    (!is_there).then_some(to)
}

impl Pages {
    pub(crate) fn fold(&mut self, page: PageId, cx: Cx) {
        let was_open = self.unfolded.remove(&page);
        if !was_open {
            self.unfolded.insert(page);
        }
        self.carrying.rest();
        cx.notify();
    }

    pub(crate) fn tree_at(&self, picks: &[Pick]) -> usize {
        let onto = self.carrying.carried_onto().copied().map(Pick::Page);
        let here = self.doc.as_ref().map(|doc| Pick::Page(doc.page.id));
        let at = |pick: Pick| picks.iter().position(|line| *line == pick);
        let found = [onto, self.tree_pick, here].into_iter().flatten();
        found.filter_map(at).next().unwrap_or(0)
    }

    pub(crate) fn pick_in_tree(&mut self, pick: Pick, cx: Cx) {
        self.tree_pick = Some(pick);
        cx.notify();
    }

    pub(crate) fn press_in_tree(&mut self, pick: Pick, cx: Cx) {
        self.tree_pick = Some(pick);
        match pick {
            Pick::Page(page) => self.open(page, cx),
            Pick::More { mine, under } => self.more_pages(mine, under, cx),
        }
    }

    pub(crate) fn tree_key(
        &mut self,
        mine: bool,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: Cx,
    ) -> bool {
        let lines = self.lines(mine);
        let picks: Vec<Pick> = lines.iter().map(|line| line.pick(mine)).collect();
        let at = self.tree_at(&picks);
        let Some(line) = lines.get(at) else {
            return false;
        };
        let rows: Vec<PageId> = pages(&lines).map(|found| found.page).collect();
        let on = match line {
            Line::Page(found) => Some(found.page),
            Line::More { .. } => None,
        };
        let carried = design::carried_by_keys(self, &rows, on.as_ref(), event, window, cx);
        carried || self.step_in_tree(line, lines.get(at + 1), event, cx)
    }

    fn step_in_tree(
        &mut self,
        line: &Line,
        next: Option<&Line>,
        event: &KeyDownEvent,
        cx: Cx,
    ) -> bool {
        let goes_in = match event.keystroke.key.as_str() {
            _ if event.keystroke.modifiers.modified() => return false,
            "right" => true,
            "left" => false,
            _ => return false,
        };
        let (folds, over) = match line {
            Line::Page(found) => (found.has_children.then_some(found.page), found.parent),
            Line::More { under, .. } => (None, *under),
        };
        let unfolded = folds.filter(|page| self.unfolded.contains(page));
        let first_inside = next.and_then(|next| match next {
            Line::Page(found) => (found.parent == unfolded).then_some(Pick::Page(found.page)),
            Line::More { .. } => None,
        });
        match (goes_in, folds, unfolded) {
            (true, Some(page), None) | (false, _, Some(page)) => self.fold(page, cx),
            (true, _, Some(_)) => self.tree_pick = first_inside.or(self.tree_pick),
            (false, _, None) => self.tree_pick = over.map(Pick::Page).or(self.tree_pick),
            (true, None, None) => {}
        }
        cx.notify();
        true
    }

    pub(crate) fn lines(&self, mine: bool) -> Vec<Line> {
        let mut lines = Vec::new();
        self.level_lines((mine, None), 0, &mut BTreeSet::new(), &mut lines);
        lines
    }

    fn level_lines(
        &self,
        (mine, under): (bool, Option<PageId>),
        depth: usize,
        drawn: &mut BTreeSet<PageId>,
        lines: &mut Vec<Line>,
    ) {
        let at = LevelAt::of(mine, under);
        for row in self.rows_at(at) {
            let stands_already = !drawn.insert(row.page);
            if stands_already {
                continue;
            }
            let has_children = row.holds | !self.rows_at(LevelAt::Under(row.page)).is_empty();
            lines.push(Line::Page(Found {
                page: row.page,
                parent: under,
                depth,
                title: row.title.clone(),
                has_children,
            }));
            let unfolds = has_children & self.unfolded.contains(&row.page);
            if unfolds {
                self.level_lines((mine, Some(row.page)), depth + 1, drawn, lines);
            }
        }
        let Some(level) = self.places.level(at) else {
            return;
        };
        let refused = level.failed().or(level.refused()).map(design::sentence);
        let ends = refused.is_none() & !level.goes_on();
        if !ends {
            lines.push(Line::More {
                under,
                depth,
                refused,
                is_reading: level.is_reading_more(),
            });
        }
    }

    pub(crate) fn more_pages(&mut self, mine: bool, under: Option<PageId>, cx: Cx) {
        if let Some(level) = self.places.level_mut(LevelAt::of(mine, under)) {
            level.more(cx);
        }
    }

    pub(crate) fn open_pages(&self) -> BTreeSet<PageId> {
        let lines = [self.lines(false), self.lines(true)];
        let opened = |row: &&Found| row.has_children & self.unfolded.contains(&row.page);
        (lines.iter().flat_map(|lines| pages(lines)))
            .filter(opened)
            .map(|row| row.page)
            .collect()
    }

    pub(crate) fn unfold_to(&mut self, page: PageId) {
        self.unfolding = Some(page);
    }

    pub(crate) fn unfold_pending(&mut self, cx: Cx) {
        let Some(address) = self.unfolding.take().and_then(address) else {
            return;
        };
        let asked = hierarchy_contract::ask::Trails {
            addresses: vec![address],
        };
        let host = cx.host();
        let read = async move { host.query(asked).await };
        cx.land(read, |view, trails, cx| {
            let trails = match trails {
                Ok(trails) => trails,
                Err(refusal) => return cx.log_refused("where a page sits", &refusal),
            };
            let above = trails.into_iter().filter_map(|(_, trail)| trail).flatten();
            view.unfolded.extend(above.filter_map(|step| match step {
                Step::Entry(above) => page_of(&above),
                Step::Folder { .. } => None,
            }));
            cx.notify();
        })
        .detach();
    }

    fn lines_with(&self, page: PageId) -> Option<(bool, Vec<Line>)> {
        let mut places = [false, true]
            .into_iter()
            .map(|mine| (mine, self.lines(mine)));
        places.find(|(_, lines)| pages(lines).any(|row| row.page == page))
    }
}

impl Carries for Pages {
    type Row = PageId;
    type Place = Place;

    fn carrying(&self) -> &Carrying<PageId> {
        &self.carrying
    }

    fn carrying_mut(&mut self) -> &mut Carrying<PageId> {
        &mut self.carrying
    }

    fn carries(&self, page: &PageId) -> bool {
        self.lines_with(*page).is_some()
    }

    fn carried_of(&self, rows: &[PageId]) -> HashSet<PageId> {
        rows.iter().copied().collect()
    }

    fn lands(&self, page: &PageId, over: &PageId, share_down: f32) -> Option<(PageId, Lands)> {
        let lands = lands_at(share_down);
        let (_, lines) = self.lines_with(*page)?;
        destination(&lines, *page, *over, lands).map(|_| (*over, lands))
    }

    fn new_place(&self, page: &PageId, (over, lands): &(PageId, Lands)) -> Option<Place> {
        let (_, lines) = self.lines_with(*page)?;
        let to = destination(&lines, *page, *over, *lands)?;
        Some(Place::of(&lines, *page, to))
    }

    fn is_open(&self, page: &PageId) -> bool {
        self.unfolded.contains(page)
    }

    fn called(&self, page: &PageId) -> String {
        let title = self.title_of(*page).unwrap_or_default();
        words::shown_title(&title).to_string()
    }

    fn in_words(&self, _: &PageId, (over, lands): &(PageId, Lands)) -> String {
        let at = design::lands_by(&self.called(over), *lands);
        let lines = self.lines_with(*over).map(|(_, lines)| lines);
        let parent = lines.and_then(|lines| {
            let mut found = pages(&lines).filter(|row| row.page == *over);
            found.next()?.parent
        });
        match parent {
            Some(parent) => format!("{at}, in {}", self.called(&parent)),
            None => at,
        }
    }

    fn let_go(&mut self, carried: LetGo<PageId>, _: &mut Window, cx: Cx) {
        let Some((mine, lines)) = self.lines_with(carried.row) else {
            return;
        };
        let row = pages(&lines).find(|row| row.page == carried.row);
        let to = destination(&lines, carried.row, carried.over, carried.lands);
        if let Some((row, to)) = row.zip(to) {
            self.file_at(mine, row, to, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Beside, Destination, Found, Lands, Line, destination, lands_at};

    fn found(page: u64, parent: Option<u64>, depth: usize) -> Line {
        Line::Page(Found {
            page,
            parent,
            depth,
            title: format!("page {page}"),
            has_children: false,
        })
    }

    fn more(under: u64, depth: usize) -> Line {
        Line::More {
            under: Some(under),
            depth,
            refused: None,
            is_reading: false,
        }
    }

    fn side() -> Vec<Line> {
        vec![
            found(1, None, 0),
            found(2, Some(1), 1),
            found(3, Some(2), 2),
            found(6, Some(1), 1),
            more(1, 1),
            found(4, None, 0),
        ]
    }

    #[test]
    fn a_row_takes_a_page_above_it_inside_it_or_below_it() {
        assert_eq!(lands_at(0.1), Lands::Above);
        assert_eq!(lands_at(0.5), Lands::Inside);
        assert_eq!(lands_at(0.9), Lands::Below);
    }

    #[test]
    fn a_drop_names_the_parent_and_the_page_it_goes_beside() {
        let side = side();
        let to = |parent, beside| Some(Destination { parent, beside });
        let (above, inside, below) = (Lands::Above, Lands::Inside, Lands::Below);
        assert_eq!(
            destination(&side, 2, 1, below),
            to(None, Beside::After(1)),
            "out to the top"
        );
        assert_eq!(destination(&side, 4, 1, inside), to(Some(1), Beside::Last));
        assert_eq!(
            destination(&side, 4, 3, above),
            to(Some(2), Beside::Before(3))
        );
        assert_eq!(
            destination(&side, 6, 1, inside),
            to(Some(1), Beside::Last),
            "pages not read yet stand after it"
        );
    }

    #[test]
    fn a_drop_under_itself_or_where_the_page_already_is_sends_nothing() {
        let side = side();
        assert_eq!(destination(&side, 1, 1, Lands::Inside), None);
        assert_eq!(destination(&side, 1, 3, Lands::Inside), None);
        assert_eq!(destination(&side, 4, 1, Lands::Below), None, "at the top");
        assert_eq!(destination(&side, 6, 2, Lands::Below), None);
        assert_eq!(destination(&side, 2, 6, Lands::Above), None);
        assert_eq!(destination(&side, 3, 2, Lands::Inside), None);
    }
}
