//! Workspace: the network's one hierarchy as the sidebar shows it, then the reader's direct rooms. The
//! folders at its top start unfolded and all else folded, until the reader folds or unfolds it on this
//! device; each level unfolded is read live, as is each program's Ungrouped that Resources shows.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use borsh::{BorshDeserialize, BorshSerialize};
use error::code;
use hierarchy_contract::{Child, Filing, Parent, Placed, Spot as Place};
use serde::{Deserialize, Serialize};
use view::Task;
use view::design::Lands;
use view::methods::{Submit, Submitted};
use view::prelude::*;
use view::stamped::Stamped;

use crate::carried::Holding;
use crate::menu::Writing;
use crate::resources::{self, Line, Picked};
use crate::titles::Called;
use crate::{Longer, Mode, Node, Sidebar, fits, shape};

/// What a level sits under: the top, a folder or an entry of the shared hierarchy, the reader's
/// direct rooms, or what a program registered that is filed nowhere.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
pub(crate) enum Holder {
    Top,
    Folder(u64),
    Entry(String),
    Direct,
    Ungrouped(String),
}

impl Holder {
    pub(crate) fn parent(&self) -> Option<Parent> {
        match self {
            Holder::Top => Some(Parent::Top),
            Holder::Folder(folder) => Some(Parent::Folder(*folder)),
            Holder::Entry(address) => Some(Parent::Entry(address.clone())),
            Holder::Direct | Holder::Ungrouped(_) => None,
        }
    }
}

/// One row of a level: a folder, or a resource by its address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    Folder(hierarchy_contract::Folder),
    Entry(String),
}

/// One level as hierarchy answered it, how many rows were asked for, and what each entry sits under
/// that hierarchy lists here in the place of one that is over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Rows {
    pub(crate) page: hierarchy_contract::PageResponse<Row>,
    pub(crate) asked: u32,
    under_the_over: BTreeMap<String, Parent>,
}

impl Rows {
    fn of(level: &Parent, page: hierarchy_contract::PageResponse<Placed>, asked: u32) -> Rows {
        let mut under_the_over = BTreeMap::new();
        let page = page.map(|placed| match placed {
            Placed::Folder(folder) => Row::Folder(folder),
            Placed::Entry(entry) => {
                if entry.parent != *level {
                    under_the_over.insert(entry.address.clone(), entry.parent);
                }
                Row::Entry(entry.address)
            }
        });
        Rows {
            page,
            asked,
            under_the_over,
        }
    }

    fn listed(page: hierarchy_contract::PageResponse<String>, asked: u32) -> Rows {
        Rows {
            page: page.map(Row::Entry),
            asked,
            under_the_over: BTreeMap::new(),
        }
    }

    fn row(&self, child: &Holder) -> Option<&Row> {
        (self.page.items.iter()).find(|row| as_holder(row) == *child)
    }

    fn entries(&self) -> Vec<String> {
        (self.page.items.iter())
            .filter_map(|row| match row {
                Row::Entry(address) => Some(address.clone()),
                Row::Folder(_) => None,
            })
            .collect()
    }
}

/// The question a level is read with: a level of the shared tree, the reader's direct rooms, or a
/// program's Ungrouped.
enum LevelAsk {
    Tree(hierarchy_contract::ask::Level),
    Direct(hierarchy_contract::ask::Personal),
    Ungrouped(hierarchy_contract::ask::Ungrouped),
}

/// Each folder and entry the shown levels hold, by the one level it is drawn under: the level
/// hierarchy read at the latest block, since levels read at one block agree.
type DrawnUnder = BTreeMap<Holder, Holder>;

/// A level the sidebar reads: its rows, how many it asks for, which of its entries hold entries
/// under them, and, at the top, which of its folders hierarchy keeps for one account (a Personal
/// Workspace).
#[derive(Default)]
pub(crate) struct Held {
    pub(crate) rows: Reread<Rows>,
    pub(crate) limit: u32,
    pub(crate) holds: Reread<BTreeSet<String>>,
    pub(crate) kept: Reread<BTreeSet<u64>>,
}

impl Held {
    pub(crate) fn shown(&self) -> Option<&Rows> {
        self.rows.ready()
    }

    fn refused(&self) -> Option<&Error> {
        let shows_what_was_asked = self.shown().is_some_and(|rows| rows.asked >= self.limit);
        match shows_what_was_asked {
            true => None,
            false => self.rows.failed().or(self.rows.refused()),
        }
    }

    fn ask_afresh(&mut self) {
        self.rows = match self.rows.take() {
            Loadable::Ready(rows) | Loadable::Reloading(rows, _) => {
                Reread::from(Loadable::Ready(rows))
            }
            Loadable::Idle | Loadable::Loading(_) | Loadable::Failed(_) => Reread::default(),
        };
    }

    fn holds(&self, address: &str) -> bool {
        (self.holds.ready()).is_some_and(|holding| holding.contains(address))
    }

    fn lists(&self) -> bool {
        self.shown().is_some_and(|rows| !rows.page.items.is_empty())
    }
}

/// Where a dragged line lands in the workspace: in a level of the shared tree at a spot among what
/// sits there, or out of the tree, Ungrouped again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Landing {
    In(Holder, Place),
    Ungrouped,
}

/// A line let go in the tree, drawn where it was let go until its op is answered and each level it
/// left or went into has been read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Moved {
    row: Row,
    holds: bool,
    into: Holder,
    place: Place,
    unread: Option<BTreeSet<Holder>>,
}

/// What an op of the tree was sent from, which a refusal of it goes back to: a press alone, a line
/// let go, or a name written.
pub(crate) enum SentFrom {
    Press,
    Line(Moved),
    Name(Writing),
}

/// What the sidebar holds of the hierarchy: each level it reads, the lines let go and not yet read
/// there, each act begun and not yet answered, and what the network refused of them, kept until
/// it was read, it is pressed away or the next act begins.
#[derive(Default)]
pub(crate) struct Workspace {
    pub(crate) levels: Stamped<BTreeMap<Holder, Held>>,
    pub(crate) refused: Vec<Refused>,
    pub(crate) out: BTreeMap<u64, Task<()>>,
    begun: u64,
    moved: Stamped<Vec<Moved>>,
}

impl Workspace {
    fn level(&mut self, holder: &Holder) -> &mut Held {
        self.levels.entry(holder.clone()).or_default()
    }

    /// The stamps of the levels read and of what was moved over them.
    pub(crate) fn stamps(&self) -> [u64; 2] {
        [self.levels.stamp(), self.moved.stamp()]
    }

    pub(crate) fn is_read(&self) -> bool {
        (self.levels.values()).all(|level| level.shown().is_some())
    }

    pub(crate) fn begins(&mut self) -> u64 {
        self.begun += 1;
        self.begun
    }

    pub(crate) fn begun_again(self) -> Workspace {
        Workspace {
            levels: Stamped::default(),
            ..self
        }
    }

    pub(crate) fn refuses(&mut self, refused: impl Into<Refused>) {
        let refused = refused.into();
        let is_news = !self.refused.contains(&refused);
        self.refused.extend(is_news.then_some(refused));
    }

    pub(crate) fn refusal_heard(&mut self) {
        self.refused.drain(..self.refused.len().min(1));
    }
}

/// What was refused, as it is said. One that holds what the person wrote, which is nowhere else by
/// then, stays until they put it away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refused {
    pub(crate) says: String,
    pub(crate) holds_what_they_wrote: bool,
}

impl From<String> for Refused {
    fn from(says: String) -> Self {
        Self {
            says,
            holds_what_they_wrote: false,
        }
    }
}

/// The address hierarchy files a program's item under: the chain-less duck:// path in ducklink's
/// one spelling.
pub(crate) fn address(program: &str, item: &str) -> Option<String> {
    let tail: Vec<&str> = match item.is_empty() {
        true => Vec::new(),
        false => item.split('/').collect(),
    };
    ducklink::path(program, &tail)
}

/// The program and item an address names, as the sidebar opens and titles it.
pub(crate) fn resource(address: &str) -> Option<(String, String)> {
    let program = ducklink::program_of(address)?;
    let written = ducklink::path(&program, &[])?;
    let rest = address.strip_prefix(&written)?;
    let item = match rest.strip_prefix('/') {
        Some(rest) => ducklink::tail(rest).ok()?.join("/"),
        None if rest.is_empty() => String::new(),
        None => return None,
    };
    Some((program, item))
}

impl Sidebar {
    pub(crate) fn follow_workspace(&mut self, cx: &mut Context<Self>) {
        let mut wanted = self.wanted_levels();
        (self.workspace.levels).retain(|holder, _| wanted.contains(holder));
        if self.moves_read() {
            wanted = self.wanted_levels();
            (self.workspace.levels).retain(|holder, _| wanted.contains(holder));
        }
        for holder in wanted {
            self.stand_level(holder.clone(), cx);
            self.stand_holds(holder.clone(), cx);
            self.stand_kept(holder, cx);
        }
    }

    /// Workspace's levels stay read once it was shown, so it stands as it was left when the reader
    /// comes back from Resources.
    fn wanted_levels(&self) -> BTreeSet<Holder> {
        let mut wanted = BTreeSet::new();
        let has_shown_the_tree = self.workspace.levels.contains_key(&Holder::Top);
        let holds_the_tree = has_shown_the_tree | (self.mode == Mode::Workspace);
        if holds_the_tree {
            self.wanted_under(&Holder::Top, &mut wanted);
        }
        let holds_the_direct_rooms = holds_the_tree & self.reader.account.is_some();
        if holds_the_direct_rooms {
            self.wanted_under(&Holder::Direct, &mut wanted);
        }
        if let Some(entered) = self.entered_app() {
            self.wanted_in_an_app(&entered.program, &mut wanted);
        }
        wanted
    }

    fn wanted_in_an_app(&self, program: &str, wanted: &mut BTreeSet<Holder>) {
        let holder = Holder::Ungrouped(program.to_owned());
        match (self.unfolded).contains(&Node::Ungrouped(program.to_owned())) {
            true => self.wanted_under(&holder, wanted),
            false => {
                wanted.insert(holder);
            }
        }
    }

    fn wanted_under(&self, holder: &Holder, wanted: &mut BTreeSet<Holder>) {
        let wanted_already = !wanted.insert(holder.clone());
        if wanted_already {
            return;
        }
        let level = self.workspace.levels.get(holder);
        let Some(rows) = level.and_then(Held::shown) else {
            return;
        };
        let let_go_here = (self.workspace.moved.iter()).filter(|moved| moved.into == *holder);
        for row in (rows.page.items.iter()).chain(let_go_here.map(|moved| &moved.row)) {
            let inner = as_holder(row);
            if self.is_open_in(holder, &inner) {
                self.wanted_under(&inner, wanted);
            }
        }
    }

    fn is_open_in(&self, level: &Holder, child: &Holder) -> bool {
        let starts_open = matches!((level, child), (Holder::Top, Holder::Folder(_)));
        self.opened.contains(child) | (starts_open & !self.closed.contains(child))
    }

    pub(crate) fn is_unfolded(&self, child: &Holder) -> bool {
        let drawn_under = self.drawn_under();
        let level = drawn_under.get(child);
        level.is_some_and(|level| self.is_open_in(level, child))
    }

    fn holds(&self, level: &Held, address: &str) -> bool {
        let inner = Holder::Entry(address.to_owned());
        let held_before_it_moved = (self.workspace.moved.iter())
            .any(|moved| moved.holds & (as_holder(&moved.row) == inner));
        level.holds(address) | held_before_it_moved
    }

    fn drawn_under(&self) -> DrawnUnder {
        let mut latest: BTreeMap<Holder, (u64, &Holder)> = BTreeMap::new();
        for (holder, level) in &self.workspace.levels {
            let Some(rows) = level.shown() else {
                continue;
            };
            for row in &rows.page.items {
                let read = latest
                    .entry(as_holder(row))
                    .or_insert((rows.page.height, holder));
                let read_later_here = read.0 < rows.page.height;
                if read_later_here {
                    *read = (rows.page.height, holder);
                }
            }
        }
        let mut drawn_under: DrawnUnder = (latest.into_iter())
            .map(|(child, (_, holder))| (child, holder.clone()))
            .collect();
        for moved in &self.workspace.moved {
            drawn_under.insert(as_holder(&moved.row), moved.into.clone());
        }
        drawn_under
    }

    pub(crate) fn draws(&self, child: &Holder) -> bool {
        self.drawn_under().contains_key(child)
    }

    pub(crate) fn reads(&self, level: &Holder) -> bool {
        (self.workspace.levels.get(level).and_then(Held::shown)).is_some()
    }

    pub(crate) fn folder_row(&self, folder: u64) -> Option<&hierarchy_contract::Folder> {
        match self.newest_row(&Holder::Folder(folder))? {
            Row::Folder(row) => Some(row),
            Row::Entry(_) => None,
        }
    }

    fn newest_row(&self, child: &Holder) -> Option<&Row> {
        let read = (self.workspace.levels.values())
            .filter_map(Held::shown)
            .filter_map(|rows| Some((rows.page.height, rows.row(child)?)))
            .max_by_key(|(height, _)| *height);
        let let_go = || (self.workspace.moved.iter()).find(|moved| as_holder(&moved.row) == *child);
        read.map(|(_, row)| row)
            .or_else(|| let_go().map(|moved| &moved.row))
    }

    fn rows_drawn_in<'a>(
        &'a self,
        holder: &Holder,
        rows: &'a Rows,
        drawn_under: &DrawnUnder,
    ) -> Vec<&'a Row> {
        let mut drawn: Vec<&Row> = (rows.page.items.iter())
            .filter(|row| drawn_under.get(&as_holder(row)) == Some(holder))
            .collect();
        let let_go_here = (self.workspace.moved.iter()).filter(|moved| moved.into == *holder);
        for moved in let_go_here {
            let row = as_holder(&moved.row);
            drawn.retain(|drawn| as_holder(drawn) != row);
            let beside = |sibling: &Child| drawn.iter().position(|row| as_child(row) == *sibling);
            let at = match &moved.place {
                Place::First => Some(0),
                Place::Before(sibling) => beside(sibling),
                Place::After(sibling) => beside(sibling).map(|before| before + 1),
                Place::Last => None,
            };
            let as_read = self.newest_row(&row).unwrap_or(&moved.row);
            drawn.insert(at.unwrap_or(drawn.len()), as_read);
        }
        drawn
    }

    fn moves(&mut self, held: &Holding, landing: &Landing) -> Option<Moved> {
        let (child, row) = match held {
            Holding::Row(_) | Holding::Group(_) => return None,
            Holding::Resource(address) => {
                (Holder::Entry(address.clone()), Row::Entry(address.clone()))
            }
            Holding::Folder(folder) => (
                Holder::Folder(*folder),
                Row::Folder(self.folder_row(*folder)?.clone()),
            ),
        };
        let (into, place) = match (landing, held) {
            (Landing::In(level, place), _) => (level.clone(), place.clone()),
            (Landing::Ungrouped, Holding::Resource(address)) => (
                Holder::Ungrouped(ducklink::program_of(address)?),
                Place::Last,
            ),
            (Landing::Ungrouped, _) => return None,
        };
        let from = self.drawn_under().remove(&child)?;
        let holds = match (&row, self.workspace.levels.get(&from)) {
            (Row::Entry(address), Some(level)) => level.holds(address),
            _ => false,
        };
        (self.workspace.moved).retain(|moved| as_holder(&moved.row) != child);
        let moved = Moved {
            row,
            holds,
            into,
            place,
            unread: None,
        };
        self.workspace.moved.push(moved.clone());
        Some(moved)
    }

    fn move_answered(&mut self, sent: &Moved, applied: bool) {
        let Some(at) = self.workspace.moved.iter().position(|moved| moved == sent) else {
            return;
        };
        if !applied {
            self.workspace.moved.remove(at);
            return;
        }
        let touched = self.levels_touched(sent);
        self.workspace.moved[at].unread = Some(touched.clone());
        for holder in touched {
            if let Some(level) = self.workspace.levels.get_mut(&holder) {
                level.rows.ask_anew();
            }
        }
        self.moves_read();
    }

    fn levels_touched(&self, moved: &Moved) -> BTreeSet<Holder> {
        let child = as_holder(&moved.row);
        let lists_it = |level: &Held| {
            let rows = level.shown().map(|rows| rows.page.items.iter());
            rows.into_iter()
                .flatten()
                .any(|row| as_holder(row) == child)
        };
        (self.workspace.levels.iter())
            .filter(|(holder, level)| (**holder == moved.into) | lists_it(level))
            .map(|(holder, _)| holder.clone())
            .collect()
    }

    fn moves_read(&mut self) -> bool {
        let Workspace { levels, moved, .. } = &mut self.workspace;
        let waits = |moved: &Moved| {
            let unread = moved.unread.as_ref();
            unread.is_none_or(|unread| unread.iter().any(|holder| levels.contains_key(holder)))
        };
        let one_is_read = !moved.iter().all(waits);
        if one_is_read {
            moved.retain(waits);
        }
        one_is_read
    }

    fn level_ask(&self, holder: &Holder, limit: u32) -> Option<LevelAsk> {
        let page = hierarchy_contract::PageRequest {
            after: None,
            limit: Some(u64::from(limit)),
        };
        let ask = match holder {
            Holder::Direct => {
                let account = self.reader.account?;
                LevelAsk::Direct(hierarchy_contract::ask::Personal { account, page })
            }
            Holder::Ungrouped(program) => LevelAsk::Ungrouped(hierarchy_contract::ask::Ungrouped {
                program: program.clone(),
                page,
            }),
            tree => LevelAsk::Tree(hierarchy_contract::ask::Level {
                parent: tree.parent()?,
                page,
            }),
        };
        Some(ask)
    }

    fn stand_level(&mut self, holder: Holder, cx: &mut Context<Self>) {
        let level = self.workspace.level(&holder);
        level.limit = level.limit.max(fits(cx));
        let limit = level.limit;
        let Some(ask) = self.level_ask(&holder, limit) else {
            return;
        };
        let (at, landed) = (holder.clone(), holder);
        match ask {
            LevelAsk::Tree(ask) => {
                let level = ask.parent.clone();
                cx.stand(
                    self,
                    move |view| &mut view.workspace.level(&at).rows,
                    ask,
                    move |page| Rows::of(&level, page, limit),
                    move |view, cx| view.level_landed(&landed, cx),
                )
            }
            LevelAsk::Direct(ask) => cx.stand(
                self,
                move |view| &mut view.workspace.level(&at).rows,
                ask,
                move |page| Rows::listed(page, limit),
                move |view, cx| view.level_landed(&landed, cx),
            ),
            LevelAsk::Ungrouped(ask) => cx.stand(
                self,
                move |view| &mut view.workspace.level(&at).rows,
                ask,
                move |page| Rows::listed(page, limit),
                move |view, cx| view.level_landed(&landed, cx),
            ),
        }
    }

    pub(crate) fn stand_again(&mut self, holder: &Holder) {
        if let Some(level) = self.workspace.levels.get_mut(holder) {
            level.ask_afresh();
        }
    }

    fn level_landed(&mut self, holder: &Holder, cx: &mut Context<Self>) {
        let level = self.workspace.levels.get(holder).map(|level| &level.rows);
        let was_read = level.is_some_and(|rows| rows.ready().is_some() & rows.refused().is_none());
        if !was_read {
            return;
        }
        let unread = (self.workspace.moved.iter_mut()).filter_map(|moved| moved.unread.as_mut());
        for unread in unread {
            unread.remove(holder);
        }
        self.moves_read();
        cx.notify();
    }

    fn holds_ask(&self, holder: &Holder) -> Option<hierarchy_contract::ask::Holds> {
        let addresses = self.workspace.levels.get(holder)?.shown()?.entries();
        (!addresses.is_empty()).then_some(hierarchy_contract::ask::Holds { addresses })
    }

    fn stand_holds(&mut self, holder: Holder, cx: &mut Context<Self>) {
        let Some(ask) = self.holds_ask(&holder) else {
            return;
        };
        cx.stand(
            self,
            move |view| &mut view.workspace.level(&holder).holds,
            ask,
            |holds| {
                (holds.into_iter())
                    .filter_map(|(address, holds)| holds.then_some(address))
                    .collect()
            },
            |_, _| {},
        );
    }

    fn kept_ask(&self, holder: &Holder) -> Option<hierarchy_contract::ask::Kept> {
        let top = *holder == Holder::Top;
        if !top {
            return None;
        }
        let rows = self.workspace.levels.get(holder)?.shown()?;
        let children: Vec<Child> = (rows.page.items.iter())
            .filter_map(|row| match row {
                Row::Folder(folder) => Some(Child::Folder(folder.id)),
                Row::Entry(_) => None,
            })
            .collect();
        (!children.is_empty()).then_some(hierarchy_contract::ask::Kept { children })
    }

    fn stand_kept(&mut self, holder: Holder, cx: &mut Context<Self>) {
        let Some(ask) = self.kept_ask(&holder) else {
            return;
        };
        cx.stand(
            self,
            move |view| &mut view.workspace.level(&holder).kept,
            ask,
            |kept| {
                (kept.into_iter())
                    .filter_map(|(child, owner)| match child {
                        Child::Folder(folder) => owner.map(|_| folder),
                        Child::Entry(_) => None,
                    })
                    .collect()
            },
            |_, _| {},
        );
    }

    pub(crate) fn kept_folder(&self, folder: u64) -> bool {
        let top = self.workspace.levels.get(&Holder::Top);
        let kept = top.and_then(|level| level.kept.ready());
        kept.is_some_and(|kept| kept.contains(&folder))
    }

    fn kept_at(&self, holder: &Holder, drawn_under: &DrawnUnder) -> bool {
        let over = holder_and_those_over_it(holder, drawn_under);
        (over.iter()).any(|at| matches!(at, Holder::Folder(folder) if self.kept_folder(*folder)))
    }

    pub(crate) fn leaves_kept(&self, held: &Holding, landing: &Landing) -> bool {
        let Holding::Resource(address) = held else {
            return false;
        };
        let drawn_under = self.drawn_under();
        let from = Holder::Entry(address.clone());
        let into = match landing {
            Landing::In(level, _) => Some(level),
            Landing::Ungrouped => None,
        };
        let stays_kept = into.is_some_and(|level| self.kept_at(level, &drawn_under));
        self.kept_at(&from, &drawn_under) & !stays_kept
    }

    pub(crate) fn toggle_held(&mut self, holder: Holder, cx: &mut Context<Self>) {
        let unfolded = !self.is_unfolded(&holder);
        self.fold_held(holder, unfolded, cx);
    }

    pub(crate) fn fold_held(
        &mut self,
        holder: Holder,
        unfolded: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let changed = self.is_unfolded(&holder) != unfolded;
        if changed {
            let (now, before) = match unfolded {
                true => (&mut self.opened, &mut self.closed),
                false => (&mut self.closed, &mut self.opened),
            };
            before.remove(&holder);
            now.insert(holder.clone());
            self.carrying.rest();
            shape::keep_held(&cx.store(), &holder, unfolded);
            cx.notify();
        }
        changed
    }

    pub(crate) fn workspace_lines(&self) -> Vec<(usize, Line)> {
        let mut lines = Vec::new();
        if let Some(refused) = self.workspace.refused.first() {
            lines.push((0, Line::Refused(refused.clone())));
        }
        let drawn_under = self.drawn_under();
        self.held_lines(&Holder::Top, 0, &drawn_under, &mut lines);
        if self.reader.account.is_some() {
            lines.push((0, Line::Head("direct", crate::sentences::direct_messages)));
            self.held_lines(&Holder::Direct, 0, &drawn_under, &mut lines);
        }
        if self.unfiles() {
            lines.push((
                0,
                Line::Head("ungrouped", crate::sentences::move_to_ungrouped),
            ));
        }
        lines
    }

    fn unfiles(&self) -> bool {
        let carried = self.carrying.carried();
        let held = carried.and_then(|row| self.held_in_the_tree(row));
        matches!(held, Some(Holding::Resource(_)))
    }

    pub(crate) fn held_in_the_tree(&self, id: &str) -> Option<Holding> {
        self.rows_in_the_tree().remove(id)
    }

    pub(crate) fn rows_in_the_tree(&self) -> HashMap<String, Holding> {
        if self.mode != Mode::Workspace {
            return HashMap::new();
        }
        (self.drawn_under().into_iter())
            .filter(|(_, level)| level.parent().is_some())
            .filter_map(|(child, _)| match child {
                Holder::Folder(folder) => {
                    Some((resources::folder_id(folder), Holding::Folder(folder)))
                }
                Holder::Entry(address) => {
                    Some((resources::filed_id(&address), Holding::Resource(address)))
                }
                Holder::Top | Holder::Direct | Holder::Ungrouped(_) => None,
            })
            .collect()
    }

    pub(crate) fn ungrouped_lines(
        &self,
        program: &str,
        depth: usize,
        lines: &mut Vec<(usize, Line)>,
    ) {
        let holder = Holder::Ungrouped(program.to_owned());
        if !(self.workspace.levels.get(&holder)).is_some_and(Held::lists) {
            return;
        }
        let unfolded = (self.unfolded).contains(&Node::Ungrouped(program.to_owned()));
        let line = Line::Ungrouped {
            program: program.to_owned(),
            unfolded,
        };
        lines.push((depth, line));
        if unfolded {
            self.held_lines(&holder, depth + 1, &self.drawn_under(), lines);
        }
    }

    pub(crate) fn ungrouped_here(&self, item: &Picked) -> bool {
        let Some(at) = address(&item.program, &item.item) else {
            return false;
        };
        let ungrouped = Holder::Ungrouped(item.program.clone());
        let level = self.workspace.levels.get(&ungrouped);
        let rows = level.and_then(Held::shown);
        let is_listed = rows.is_some_and(|rows| rows.entries().contains(&at));
        is_listed | self.is_ungrouped_on_desk(&at)
    }

    fn held_lines(
        &self,
        holder: &Holder,
        depth: usize,
        drawn_under: &DrawnUnder,
        lines: &mut Vec<(usize, Line)>,
    ) {
        let level = self.workspace.levels.get(holder);
        let shown = level.and_then(Held::shown);
        let refusal = level.and_then(Held::refused);
        let refused = refusal.map(|why| Line::Held(holder.clone(), design::sentence(why)));
        let reading = || Line::Reading(format!("held-end-{holder:?}"));
        let Some((level, rows)) = level.zip(shown) else {
            self.naming_line(holder, depth, lines);
            lines.push((depth, refused.unwrap_or_else(reading)));
            return;
        };
        let drawn = self.rows_drawn_in(holder, rows, drawn_under);
        for row in drawn {
            match row {
                Row::Folder(folder) => {
                    let inner = Holder::Folder(folder.id);
                    let unfolded = self.is_open_in(holder, &inner);
                    let folder_line = Line::Folder {
                        folder: folder.id,
                        name: folder.name.clone(),
                        unfolded,
                        kept: self.kept_folder(folder.id),
                    };
                    lines.push((depth, folder_line));
                    if unfolded {
                        self.held_lines(&inner, depth + 1, drawn_under, lines);
                    }
                }
                Row::Entry(address) => {
                    self.entry_line((holder, level), address, depth, drawn_under, lines)
                }
            }
        }
        self.naming_line(holder, depth, lines);
        let more_is_asked = level.limit > rows.asked;
        let goes_on = (rows.page.next.is_some()).then(|| match more_is_asked {
            true => reading(),
            false => Line::More {
                list: Longer::Held(holder.clone()),
                asked: rows.asked,
            },
        });
        lines.extend(refused.or(goes_on).map(|line| (depth, line)));
    }

    fn naming_line(&self, holder: &Holder, depth: usize, lines: &mut Vec<(usize, Line)>) {
        let names_here = (self.over.naming()).is_some_and(|naming| naming.new_in(holder));
        if names_here {
            lines.push((depth, Line::Naming));
        }
    }

    fn entry_line(
        &self,
        (holder, level): (&Holder, &Held),
        address: &str,
        depth: usize,
        drawn_under: &DrawnUnder,
        lines: &mut Vec<(usize, Line)>,
    ) {
        let Some((program, item)) = resource(address) else {
            return;
        };
        let called = self.entry_title(&program, &item);
        if called == Called::Nothing {
            return;
        }
        let title = called.name();
        let inner = Holder::Entry(address.to_owned());
        let holds = self.holds(level, address);
        let unfolded = holds & self.is_open_in(holder, &inner);
        lines.push((
            depth,
            Line::Filed {
                address: address.to_owned(),
                icon: self.icon(&program),
                program,
                item,
                title,
                holds,
                unfolded,
            },
        ));
        if unfolded {
            self.held_lines(&inner, depth + 1, drawn_under, lines);
        }
    }

    pub(crate) fn workspace_entries(&self) -> Vec<(String, String)> {
        (self.workspace.levels.values())
            .filter_map(Held::shown)
            .flat_map(Rows::entries)
            .filter_map(|address| resource(&address))
            .collect()
    }

    pub(crate) fn file(&mut self, filings: Vec<Filing>, cx: &mut Context<Self>) {
        if filings.is_empty() {
            return;
        }
        self.send_op(hierarchy_contract::Op::File { filings }, cx);
    }

    pub(crate) fn may_arrange(&self) -> bool {
        !self.only_reads
    }

    pub(crate) fn send_op(&mut self, op: hierarchy_contract::Op, cx: &mut Context<Self>) {
        self.send(op, SentFrom::Press, cx);
    }

    pub(crate) fn send(
        &mut self,
        op: hierarchy_contract::Op,
        from: SentFrom,
        cx: &mut Context<Self>,
    ) {
        self.workspace.refused.clear();
        let begun = self.workspace.begins();
        let asked = cx.host().ask::<Submit<hierarchy_contract::Contract>>(op);
        let sending = cx.land(asked, move |view, sent, cx| {
            view.workspace.out.remove(&begun);
            let refused = refused_words(&sent);
            if let SentFrom::Line(moved) = &from {
                view.move_answered(moved, refused.is_none());
            }
            let said = match (refused, from) {
                (Some(why), SentFrom::Name(writing)) => {
                    Some(view.name_refused(writing, may_go_again(&sent), why))
                }
                (refused, _) => refused.map(Refused::from),
            };
            if let Some(said) = said {
                view.workspace.refuses(said);
            }
            cx.notify();
        });
        self.workspace.out.insert(begun, sending);
    }

    pub(crate) fn lands_in_the_tree(
        &self,
        held: &Holding,
        over: &str,
        share_down: f32,
    ) -> Option<Lands> {
        let over = self.line_of(over)?;
        let lands = match &over {
            Line::Folder { .. } => Lands::on_a_holder(share_down),
            Line::Filed { .. } if share_down < 0.5 => Lands::Above,
            _ => Lands::Below,
        };
        self.landing_on(held, &over, lands).map(|_| lands)
    }

    pub(crate) fn landing_on(&self, held: &Holding, over: &Line, lands: Lands) -> Option<Landing> {
        let drawn_under = self.drawn_under();
        let landing = match over {
            Line::Folder {
                folder, unfolded, ..
            } => {
                let sibling = Child::Folder(*folder);
                let level = drawn_under.get(&Holder::Folder(*folder))?.clone();
                let inside = Holder::Folder(*folder);
                match lands {
                    Lands::Above => Landing::In(level, Place::Before(sibling)),
                    Lands::Inside => Landing::In(inside, Place::Last),
                    Lands::Below if *unfolded => Landing::In(inside, Place::First),
                    Lands::Below => Landing::In(level, Place::After(sibling)),
                }
            }
            Line::Filed { address, .. } => {
                let sibling = Child::Entry(address.clone());
                let level = drawn_under.get(&Holder::Entry(address.clone()))?.clone();
                match lands {
                    Lands::Above => Landing::In(level, Place::Before(sibling)),
                    Lands::Inside => return None,
                    Lands::Below => Landing::In(level, Place::After(sibling)),
                }
            }
            Line::Head("ungrouped", _) => Landing::Ungrouped,
            _ => return None,
        };
        self.takes(held, &landing).then_some(landing)
    }

    fn takes(&self, held: &Holding, landing: &Landing) -> bool {
        if !self.may_arrange() {
            return false;
        }
        let Landing::In(level, place) = landing else {
            return matches!(held, Holding::Resource(_));
        };
        let Some((parent, _)) = self.filed_at(held, level, place) else {
            return false;
        };
        let next_to = beside(place);
        let next_to_itself = match (held, next_to) {
            (Holding::Resource(address), Some(Child::Entry(sibling))) => sibling == address,
            (Holding::Folder(folder), Some(Child::Folder(sibling))) => sibling == folder,
            _ => false,
        };
        let (itself, a_folder) = match held {
            Holding::Row(_) | Holding::Group(_) => return false,
            Holding::Resource(address) => (Holder::Entry(address.clone()), false),
            Holding::Folder(folder) => (Holder::Folder(*folder), true),
        };
        let under_itself = holder_and_those_over_it(level, &self.drawn_under()).contains(&itself);
        let a_folder_in_an_entry = a_folder & matches!(parent, Parent::Entry(_));
        !next_to_itself & !under_itself & !a_folder_in_an_entry
    }

    /// A place in a level, as hierarchy files it. A row listed there in the place of one that is over sits
    /// under that one, so a place beside it is said by what stands on its other side, or by the end of
    /// the level where nothing does. Only a place between two such rows is under the one that is over.
    fn filed_at(&self, held: &Holding, level: &Holder, place: &Place) -> Option<(Parent, Place)> {
        let parent = level.parent()?;
        let rows = self.workspace.levels.get(level).and_then(Held::shown);
        let over_it = |sibling: &Child| match sibling {
            Child::Entry(address) => rows?.under_the_over.get(address),
            Child::Folder(_) => None,
        };
        let Some((sibling, over)) =
            beside(place).and_then(|sibling| Some((sibling, over_it(sibling)?)))
        else {
            return Some((parent, place.clone()));
        };
        let (mut others, is_all) = self.siblings(level, &self.drawn_under())?;
        others.retain(|child| Some(child) != held.child().as_ref());
        let at = others.iter().position(|child| child == sibling)?;
        let is_before = matches!(place, Place::Before(_));
        let (other_side, end) = match is_before {
            true => (at.checked_sub(1), Some(Place::First)),
            false => (Some(at + 1), is_all.then_some(Place::Last)),
        };
        let in_the_level = match other_side.and_then(|at| others.get(at)) {
            None => end,
            Some(other) if over_it(other).is_some() => None,
            Some(other) if is_before => Some(Place::After(other.clone())),
            Some(other) => Some(Place::Before(other.clone())),
        };
        Some(match in_the_level {
            Some(place) => (parent, place),
            None => (over.clone(), place.clone()),
        })
    }

    /// What a level is drawn to hold, in order, and whether that is all of it.
    fn siblings(&self, level: &Holder, drawn_under: &DrawnUnder) -> Option<(Vec<Child>, bool)> {
        let rows = self.workspace.levels.get(level).and_then(Held::shown)?;
        let drawn = self.rows_drawn_in(level, rows, drawn_under);
        let children = drawn.into_iter().map(as_child).collect();
        Some((children, rows.page.next.is_none()))
    }

    /// `landing` said one way for each place: right after what comes before it, or first. Before a
    /// row and after the row above it are one place.
    pub(crate) fn settled(&self, held: &Child, landing: &Landing) -> Landing {
        let Landing::In(level, place) = landing else {
            return landing.clone();
        };
        let Some((mut others, is_all)) = self.siblings(level, &self.drawn_under()) else {
            return landing.clone();
        };
        others.retain(|child| child != held);
        let place = match place {
            Place::Before(sibling) => match others.iter().position(|child| child == sibling) {
                Some(at) => right_after(others[..at].last()),
                None => place.clone(),
            },
            Place::Last if is_all => right_after(others.last()),
            Place::Last | Place::First | Place::After(_) => place.clone(),
        };
        Landing::In(level.clone(), place)
    }

    /// Where a row stands now, said as [`Self::settled`] says a landing.
    pub(crate) fn stands(&self, child: &Child) -> Option<Landing> {
        let drawn_under = self.drawn_under();
        let level = drawn_under.get(&holder_of(child))?;
        let (children, _) = self.siblings(level, &drawn_under)?;
        let at = children.iter().position(|other| other == child)?;
        Some(Landing::In(
            level.clone(),
            right_after(children[..at].last()),
        ))
    }

    pub(crate) fn landed(&mut self, held: Holding, landing: Landing, cx: &mut Context<Self>) {
        let Some(op) = self.landing_op(&held, &landing) else {
            return;
        };
        let moved = self.moves(&held, &landing);
        self.send(op, moved.map_or(SentFrom::Press, SentFrom::Line), cx);
    }

    fn landing_op(&self, held: &Holding, landing: &Landing) -> Option<hierarchy_contract::Op> {
        let (level, place) = match (held, landing) {
            (_, Landing::In(level, place)) => (level, place),
            (Holding::Resource(address), Landing::Ungrouped) => {
                let addresses = vec![address.clone()];
                return Some(hierarchy_contract::Op::Unfile { addresses });
            }
            _ => return None,
        };
        let (parent, spot) = self.filed_at(held, level, place)?;
        Some(match held {
            Holding::Resource(address) => {
                let stays_kept = self.is_kept(held) & !self.leaves_kept(held, landing);
                let filings = vec![Filing {
                    address: address.clone(),
                    parent,
                    spot,
                }];
                match stays_kept {
                    true => hierarchy_contract::Op::FileKept { filings },
                    false => hierarchy_contract::Op::File { filings },
                }
            }
            Holding::Folder(folder) => hierarchy_contract::Op::MoveFolder {
                folder: *folder,
                parent: match parent {
                    Parent::Top => None,
                    Parent::Folder(into) => Some(into),
                    Parent::Entry(_) => return None,
                },
                spot,
            },
            Holding::Row(_) | Holding::Group(_) => return None,
        })
    }

    fn is_kept(&self, held: &Holding) -> bool {
        match held {
            Holding::Resource(address) => {
                self.kept_at(&Holder::Entry(address.clone()), &self.drawn_under())
            }
            Holding::Folder(_) | Holding::Row(_) | Holding::Group(_) => false,
        }
    }
}

fn refusal(sent: &Result<Submitted, Error>) -> Option<&Error> {
    match sent {
        Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => Some(refusal),
        Ok(Submitted::Applied { .. } | Submitted::InDoubt { .. }) => None,
    }
}

fn refused_words(sent: &Result<Submitted, Error>) -> Option<String> {
    let said = view::design::failure(sent)?;
    Some(match refusal(sent).map(|refusal| refusal.code.as_str()) {
        Some(code::NOT_FOUND) => say!(that_didnt_go_through_that).into(),
        Some(code::STALE) => say!(that_didnt_go_through_where).into(),
        _ => said,
    })
}

fn may_go_again(sent: &Result<Submitted, Error>) -> bool {
    refusal(sent).is_some_and(|refusal| {
        let has_a_folder = refusal.code != code::NOT_FOUND;
        has_a_folder & view::host::did_not_go(refusal)
    })
}

fn beside(place: &Place) -> Option<&Child> {
    match place {
        Place::Before(sibling) | Place::After(sibling) => Some(sibling),
        Place::First | Place::Last => None,
    }
}

fn holder_and_those_over_it(holder: &Holder, drawn_under: &DrawnUnder) -> Vec<Holder> {
    let mut over = vec![holder.clone()];
    while let Some(level) = over.last().and_then(|at| drawn_under.get(at)) {
        if over.contains(level) {
            break;
        }
        over.push(level.clone());
    }
    over
}

fn right_after(sibling: Option<&Child>) -> Place {
    match sibling {
        Some(sibling) => Place::After(sibling.clone()),
        None => Place::First,
    }
}

fn as_child(row: &Row) -> Child {
    match row {
        Row::Folder(folder) => Child::Folder(folder.id),
        Row::Entry(address) => Child::Entry(address.clone()),
    }
}

fn holder_of(child: &Child) -> Holder {
    match child {
        Child::Folder(folder) => Holder::Folder(*folder),
        Child::Entry(address) => Holder::Entry(address.clone()),
    }
}

fn as_holder(row: &Row) -> Holder {
    holder_of(&as_child(row))
}
