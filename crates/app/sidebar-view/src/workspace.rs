//! Workspace: the network's one hierarchy as the sidebar shows it, the same for everyone. The top
//! and each folder or entry unfolded on this device is a level hierarchy answers live, an entry's
//! fold shows where hierarchy says entries sit under it, and Ungrouped lists each program's top
//! level less what hierarchy has filed, each folding as a filed entry does. Dropping a row files it;
//! folders are made and kept here, and what hierarchy refuses shows until it is pressed.
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize};
use hierarchy::{Child, Filing, Parent, Placed, Spot as Place};
use serde::{Deserialize, Serialize};
use view::methods::{FolderRow, Submit};
use view::prelude::*;

use crate::resources::{Line, Mark};
use crate::{FoldState, Holding, LOADING, MORE, Mode, Sidebar, shape};

/// What a level sits under: the top, a folder or an entry, as hierarchy's `Parent`, ordered so the
/// sidebar keys its levels and unfolded rows by it.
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
}

impl Holder {
    pub(crate) fn parent(&self) -> Parent {
        match self {
            Holder::Top => Parent::Top,
            Holder::Folder(folder) => Parent::Folder(*folder),
            Holder::Entry(address) => Parent::Entry(address.clone()),
        }
    }
}

/// One level as hierarchy answered it: its rows in order, whether more sit past them, and the
/// block hierarchy read it at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rows {
    pub(crate) placed: Vec<Placed>,
    pub(crate) more: bool,
    pub(crate) height: u64,
}

impl Rows {
    fn of(page: hierarchy::PageResponse<Placed>) -> Rows {
        Rows {
            more: page.next.is_some(),
            height: page.height,
            placed: page.items,
        }
    }

    fn entries(&self) -> Vec<String> {
        (self.placed.iter())
            .filter_map(|row| match row {
                Placed::Entry(entry) => Some(entry.address.clone()),
                Placed::Folder(_) => None,
            })
            .collect()
    }
}

/// Each folder and entry the shown levels hold, by the one level it is drawn under: the level
/// hierarchy read at the latest block, since levels read at one block agree.
type DrawnUnder = BTreeMap<Holder, Holder>;

/// A level the sidebar reads: its rows, how many it asked for, and which of its entries hold
/// entries under them.
#[derive(Default)]
pub(crate) struct Held {
    pub(crate) rows: Live<Rows>,
    pub(crate) limit: u32,
    pub(crate) holds: Live<Vec<(String, bool)>>,
}

impl Held {
    fn shown(&self) -> Option<&Rows> {
        self.rows.ready()
    }

    fn holds(&self, address: &str) -> bool {
        (self.holds.ready().into_iter().flatten()).any(|(held, holds)| (held == address) & *holds)
    }
}

/// Where a dragged line lands in the workspace: in a level at a spot among what sits there, or
/// back in Ungrouped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Landing {
    In(Holder, Place),
    Ungrouped,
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
        if self.mode != Mode::Workspace {
            self.levels.clear();
            self.unfiled.clear();
            self.unfiled_holds.clear();
            return;
        }
        let mut wanted = BTreeSet::new();
        self.wanted_under(&Holder::Top, &mut wanted);
        let drawn_under = self.drawn_under();
        for holder in self.unfolded_ungrouped(&drawn_under) {
            self.wanted_under(&holder, &mut wanted);
        }
        self.levels.retain(|holder, _| wanted.contains(holder));
        for holder in wanted {
            self.stand_level(holder, cx);
        }
    }

    fn wanted_under(&self, holder: &Holder, wanted: &mut BTreeSet<Holder>) {
        wanted.insert(holder.clone());
        let Some(rows) = self.levels.get(holder).and_then(Held::shown) else {
            return;
        };
        for row in &rows.placed {
            let inner = as_holder(row);
            if self.opened.contains(&inner) {
                self.wanted_under(&inner, wanted);
            }
        }
    }

    fn drawn_under(&self) -> DrawnUnder {
        let mut latest: BTreeMap<Holder, (u64, &Holder)> = BTreeMap::new();
        for (holder, level) in &self.levels {
            let Some(rows) = level.shown() else {
                continue;
            };
            for row in &rows.placed {
                let read = latest
                    .entry(as_holder(row))
                    .or_insert((rows.height, holder));
                let read_later_here = read.0 < rows.height;
                if read_later_here {
                    *read = (rows.height, holder);
                }
            }
        }
        (latest.into_iter())
            .map(|(child, (_, holder))| (child, holder.clone()))
            .collect()
    }

    fn limit_of(&self, holder: &Holder) -> u32 {
        let fits = self.fits.max(1);
        self.levels
            .get(holder)
            .map_or(fits, |level| level.limit.max(fits))
    }

    fn level_ask(&self, holder: &Holder) -> hierarchy::ask::Level {
        hierarchy::ask::Level {
            parent: holder.parent(),
            page: hierarchy::PageRequest {
                after: None,
                limit: Some(u64::from(self.limit_of(holder))),
            },
        }
    }

    fn stand_level(&mut self, holder: Holder, cx: &mut Context<Self>) {
        let limit = self.limit_of(&holder);
        self.levels.entry(holder.clone()).or_default().limit = limit;
        let ask = self.level_ask(&holder);
        let (at, read, landed) = (holder.clone(), holder.clone(), holder);
        cx.live_then(
            self,
            move |view| &mut view.levels.entry(at.clone()).or_default().rows,
            ask,
            |page| Some(Rows::of(page)),
            move |view, cx| view.read_level(read.clone(), cx),
            move |view, cx| view.level_landed(&landed, cx),
        );
    }

    fn read_level(&mut self, holder: Holder, cx: &mut Context<Self>) {
        let ask = self.level_ask(&holder);
        let (at, again, landed) = (holder.clone(), holder.clone(), holder);
        cx.reread_then(
            self,
            move |view| &mut *view.levels.entry(at.clone()).or_default().rows,
            move |_, cx| {
                let host = cx.host().clone();
                async move { host.query(ask).await.map(Rows::of) }
            },
            move |view, cx| view.read_level(again, cx),
            move |view, cx| view.level_landed(&landed, cx),
        );
    }

    fn level_landed(&mut self, holder: &Holder, cx: &mut Context<Self>) {
        self.stand_holds(holder.clone(), cx);
        self.follow_workspace(cx);
        self.ask_titles(cx);
        self.offer_findable(cx);
        cx.notify();
    }

    fn holds_ask(&self, holder: &Holder) -> Option<hierarchy::ask::Holds> {
        let addresses = self.levels.get(holder)?.shown()?.entries();
        (!addresses.is_empty()).then_some(hierarchy::ask::Holds { addresses })
    }

    fn stand_holds(&mut self, holder: Holder, cx: &mut Context<Self>) {
        let Some(ask) = self.holds_ask(&holder) else {
            return;
        };
        let (at, read) = (holder.clone(), holder);
        cx.live(
            self,
            move |view| &mut view.levels.entry(at.clone()).or_default().holds,
            ask,
            Some,
            move |view, cx| view.read_holds(read.clone(), cx),
        );
    }

    fn read_holds(&mut self, holder: Holder, cx: &mut Context<Self>) {
        let Some(ask) = self.holds_ask(&holder) else {
            return;
        };
        let (at, again) = (holder.clone(), holder);
        cx.reread(
            self,
            move |view| &mut *view.levels.entry(at.clone()).or_default().holds,
            move |_, cx| {
                let host = cx.host().clone();
                async move { host.query(ask).await }
            },
            move |view, cx| view.read_holds(again, cx),
        );
    }

    pub(crate) fn more_in(&mut self, holder: &Holder, cx: &mut Context<Self>) {
        let grown = self.limit_of(holder).saturating_add(self.fits.max(1));
        self.levels.entry(holder.clone()).or_default().limit = grown;
        self.stand_level(holder.clone(), cx);
        cx.notify();
    }

    pub(crate) fn toggle_held(&mut self, holder: Holder, cx: &mut Context<Self>) {
        let unfolded = !self.opened.contains(&holder);
        self.fold_held(holder, unfolded, cx);
        cx.notify();
    }

    pub(crate) fn fold_held(
        &mut self,
        holder: Holder,
        unfolded: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let changed = match unfolded {
            true => self.opened.insert(holder.clone()),
            false => self.opened.remove(&holder),
        };
        if changed {
            shape::keep_held(&cx.store(), &holder, unfolded);
            self.follow_workspace(cx);
        }
        changed
    }

    fn unfiled_ask(&self, program: &str) -> Option<hierarchy::ask::Where> {
        let fold = self.followed.get(&(program.to_owned(), None))?;
        let addresses: Vec<String> = (fold.rows.iter())
            .filter_map(|row| listed_address(program, row))
            .collect();
        (!addresses.is_empty()).then_some(hierarchy::ask::Where { addresses })
    }

    pub(crate) fn stand_unfiled(&mut self, program: &str, cx: &mut Context<Self>) {
        if self.mode != Mode::Workspace {
            return;
        }
        let Some(ask) = self.unfiled_ask(program) else {
            self.unfiled.remove(program);
            self.unfiled_holds.remove(program);
            return;
        };
        let (at, read, landed) = (program.to_owned(), program.to_owned(), program.to_owned());
        cx.live_then(
            self,
            move |view| view.unfiled.entry(at.clone()).or_default(),
            ask,
            Some,
            move |view, cx| view.read_unfiled(read.clone(), cx),
            move |view, cx| view.unfiled_landed(&landed, cx),
        );
        self.stand_unfiled_holds(program, cx);
    }

    fn read_unfiled(&mut self, program: String, cx: &mut Context<Self>) {
        let Some(ask) = self.unfiled_ask(&program) else {
            return;
        };
        let (at, again, landed) = (program.clone(), program.clone(), program);
        cx.reread_then(
            self,
            move |view| &mut **view.unfiled.entry(at.clone()).or_default(),
            move |_, cx| {
                let host = cx.host().clone();
                async move { host.query(ask).await }
            },
            move |view, cx| view.read_unfiled(again, cx),
            move |view, cx| view.unfiled_landed(&landed, cx),
        );
    }

    fn unfiled_landed(&mut self, program: &str, cx: &mut Context<Self>) {
        let level = (program.to_owned(), None);
        let all_filed = self.every_listed_row_filed(program);
        let more = self.followed.get(&level).is_some_and(|fold| fold.more);
        if all_filed & more {
            self.more(&level, cx);
        }
        self.follow_workspace(cx);
        cx.notify();
    }

    fn filed_by_where(&self, program: &str) -> Option<BTreeMap<&str, bool>> {
        let answers = self.unfiled.get(program)?.ready()?;
        let filed = (answers.iter()).map(|(address, under)| (address.as_str(), under.is_some()));
        Some(filed.collect())
    }

    fn every_listed_row_filed(&self, program: &str) -> bool {
        let Some(fold) = self.followed.get(&(program.to_owned(), None)) else {
            return false;
        };
        let Some(filed) = self.filed_by_where(program) else {
            return false;
        };
        (fold.rows.iter())
            .filter_map(|row| listed_address(program, row))
            .all(|at| filed.get(at.as_str()) == Some(&true))
    }

    fn unfiled_holds_ask(&self, program: &str) -> Option<hierarchy::ask::Holds> {
        let addresses = self.unfiled_ask(program)?.addresses;
        Some(hierarchy::ask::Holds { addresses })
    }

    fn stand_unfiled_holds(&mut self, program: &str, cx: &mut Context<Self>) {
        let Some(ask) = self.unfiled_holds_ask(program) else {
            return;
        };
        let (at, read) = (program.to_owned(), program.to_owned());
        cx.live(
            self,
            move |view| view.unfiled_holds.entry(at.clone()).or_default(),
            ask,
            Some,
            move |view, cx| view.read_unfiled_holds(read.clone(), cx),
        );
    }

    fn read_unfiled_holds(&mut self, program: String, cx: &mut Context<Self>) {
        let Some(ask) = self.unfiled_holds_ask(&program) else {
            return;
        };
        let (at, again) = (program.clone(), program);
        cx.reread(
            self,
            move |view| &mut **view.unfiled_holds.entry(at.clone()).or_default(),
            move |_, cx| {
                let host = cx.host().clone();
                async move { host.query(ask).await }
            },
            move |view, cx| view.read_unfiled_holds(again, cx),
        );
    }

    fn unfiled_holds(&self, program: &str, address: &str) -> bool {
        let held = self
            .unfiled_holds
            .get(program)
            .and_then(|live| live.ready());
        (held.into_iter().flatten()).any(|(at, holds)| (at == address) & *holds)
    }

    fn unfolded_ungrouped(&self, drawn_under: &DrawnUnder) -> Vec<Holder> {
        let mut unfolded = Vec::new();
        for program in self.unfiled_holds.keys() {
            for (item, _) in self.ungrouped_rows(program, drawn_under) {
                let Some(at) = address(program, &item) else {
                    continue;
                };
                let holder = Holder::Entry(at);
                if self.opened.contains(&holder) {
                    unfolded.push(holder);
                }
            }
        }
        unfolded
    }

    fn ungrouped_rows(&self, program: &str, drawn_under: &DrawnUnder) -> Vec<(String, String)> {
        let Some(fold) = self.followed.get(&(program.to_owned(), None)) else {
            return Vec::new();
        };
        let Some(filed) = self.filed_by_where(program) else {
            return Vec::new();
        };
        (fold.rows.iter())
            .filter_map(|row| {
                let (item, title) = listed_item(row);
                let at = address(program, &item)?;
                let where_names_it_unfiled = filed.get(at.as_str()) == Some(&false);
                let a_level_draws_it = drawn_under.contains_key(&Holder::Entry(at));
                (where_names_it_unfiled & !a_level_draws_it).then_some((item, title))
            })
            .collect()
    }

    pub(crate) fn workspace_lines(&self) -> Vec<(usize, Line)> {
        let mut lines = Vec::new();
        if let Some(refused) = &self.refused {
            lines.push((0, Line::Refused(refused.clone())));
        }
        let drawn_under = self.drawn_under();
        self.held_lines(&Holder::Top, 0, &drawn_under, &mut lines);
        lines.push((0, Line::Head("ungrouped", "Ungrouped")));
        for row in (self.rail.rows.iter()).filter(|row| crate::shelved(row)) {
            self.ungrouped_lines(&row.program, &drawn_under, &mut lines);
        }
        lines
    }

    fn ungrouped_lines(
        &self,
        program: &str,
        drawn_under: &DrawnUnder,
        lines: &mut Vec<(usize, Line)>,
    ) {
        let level = (program.to_owned(), None);
        let Some(fold) = self.followed.get(&level) else {
            return;
        };
        let icon = self.icon(program);
        for (item, title) in self.ungrouped_rows(program, drawn_under) {
            let held = address(program, &item).filter(|at| self.unfiled_holds(program, at));
            let Some(at) = held else {
                let entry = Line::Entry {
                    program: program.to_owned(),
                    item,
                    title,
                    icon: icon.clone(),
                };
                lines.push((0, entry));
                continue;
            };
            let inner = Holder::Entry(at.clone());
            let unfolded = self.opened.contains(&inner);
            let holder = Line::Filed {
                address: at,
                program: program.to_owned(),
                item,
                title,
                icon: icon.clone(),
                holds: true,
                unfolded,
            };
            lines.push((0, holder));
            if unfolded {
                self.held_lines(&inner, 1, drawn_under, lines);
            }
        }
        let end = match &fold.state {
            FoldState::Shown if fold.more => Some((MORE.to_owned(), true)),
            FoldState::Failed(why) => Some((why.clone(), false)),
            _ => None,
        };
        if let Some((words, more)) = end {
            lines.push((
                0,
                Line::End {
                    program: program.to_owned(),
                    folder: None,
                    words,
                    more,
                },
            ));
        }
    }

    fn held_lines(
        &self,
        holder: &Holder,
        depth: usize,
        drawn_under: &DrawnUnder,
        lines: &mut Vec<(usize, Line)>,
    ) {
        let level = self.levels.get(holder);
        let shown = level.and_then(Held::shown);
        let Some((level, rows)) = level.zip(shown) else {
            let words = match level.map(|level| &**level.rows) {
                Some(Loadable::Failed(refusal)) => refusal.to_string(),
                _ => LOADING.to_owned(),
            };
            lines.push((depth, Line::Held(holder.clone(), words, false)));
            return;
        };
        for row in &rows.placed {
            let drawn_here = drawn_under.get(&as_holder(row)) == Some(holder);
            if !drawn_here {
                continue;
            }
            match row {
                Placed::Folder(folder) => {
                    let inner = Holder::Folder(folder.id);
                    let unfolded = self.opened.contains(&inner);
                    let folder_line = Line::Folder {
                        folder: folder.id,
                        name: folder.name.clone(),
                        unfolded,
                    };
                    lines.push((depth, folder_line));
                    if unfolded {
                        self.held_lines(&inner, depth + 1, drawn_under, lines);
                    }
                }
                Placed::Entry(entry) => {
                    self.entry_line(level, &entry.address, depth, drawn_under, lines)
                }
            }
        }
        self.naming_line(holder, depth, lines);
        if rows.more {
            lines.push((depth, Line::Held(holder.clone(), MORE.to_owned(), true)));
        }
    }

    fn naming_line(&self, holder: &Holder, depth: usize, lines: &mut Vec<(usize, Line)>) {
        let names_here = (self.naming.as_ref()).is_some_and(|naming| naming.new_in(holder));
        if names_here {
            lines.push((depth, Line::Naming));
        }
    }

    fn entry_line(
        &self,
        level: &Held,
        address: &str,
        depth: usize,
        drawn_under: &DrawnUnder,
        lines: &mut Vec<(usize, Line)>,
    ) {
        let Some((program, item)) = resource(address) else {
            return;
        };
        let named = (program.clone(), item.clone());
        if self.ended.contains(&named) {
            return;
        }
        let title = (self.entry_titles.get(&named).cloned()).unwrap_or_else(|| item.clone());
        let holds = level.holds(address);
        let inner = Holder::Entry(address.to_owned());
        let unfolded = holds & self.opened.contains(&inner);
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
        (self.levels.values())
            .filter_map(Held::shown)
            .flat_map(Rows::entries)
            .filter_map(|address| resource(&address))
            .collect()
    }

    pub(crate) fn file(&mut self, filings: Vec<Filing>, cx: &mut Context<Self>) {
        if filings.is_empty() {
            return;
        }
        self.send_op(hierarchy::Op::File { filings }, cx);
    }

    pub(crate) fn unfile(&mut self, address: String, cx: &mut Context<Self>) {
        let addresses = vec![address];
        self.send_op(hierarchy::Op::Unfile { addresses }, cx);
    }

    pub(crate) fn send_op(&mut self, op: hierarchy::Op, cx: &mut Context<Self>) {
        self.refused = None;
        let asked = cx.host().ask::<Submit<hierarchy::Hierarchy>>(op);
        cx.land(asked, |view, sent, cx| {
            view.refused = view::design::failure(&sent);
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn landing_on(&self, held: &Holding, over: &str, down: f32) -> Option<Landing> {
        let drawn_under = self.drawn_under();
        let landing = match self.line_of(over)? {
            Line::Folder {
                folder, unfolded, ..
            } => {
                let level = drawn_under.get(&Holder::Folder(folder))?.clone();
                landing_on_a_folder(folder, level, unfolded, down)
            }
            Line::Filed { address, .. } => {
                let level = drawn_under.get(&Holder::Entry(address.clone())).cloned();
                let sibling = Child::Entry(address);
                match level {
                    Some(level) if down < 0.5 => Landing::In(level, Place::Before(sibling)),
                    Some(level) => Landing::In(level, Place::After(sibling)),
                    None => Landing::Ungrouped,
                }
            }
            Line::Head(..) | Line::Entry { .. } => Landing::Ungrouped,
            _ => return None,
        };
        self.takes(held, &landing).then_some(landing)
    }

    fn takes(&self, held: &Holding, landing: &Landing) -> bool {
        let Landing::In(level, place) = landing else {
            return matches!(held, Holding::Resource(_));
        };
        let next_to = match place {
            Place::Before(sibling) | Place::After(sibling) => Some(sibling),
            Place::First | Place::Last => None,
        };
        let next_to_itself = match (held, next_to) {
            (Holding::Resource(address), Some(Child::Entry(sibling))) => sibling == address,
            (Holding::Folder(folder), Some(Child::Folder(sibling))) => sibling == folder,
            _ => false,
        };
        let where_a_folder_never_goes = match (held, level) {
            (Holding::Folder(folder), Holder::Folder(into)) => self.folder_within(*into, *folder),
            (Holding::Folder(_), Holder::Entry(_)) => true,
            _ => false,
        };
        !next_to_itself & !where_a_folder_never_goes
    }

    fn folder_within(&self, inner: u64, outer: u64) -> bool {
        let mut at = Some(inner);
        while let Some(folder) = at {
            if folder == outer {
                return true;
            }
            at = self.folder_row(folder).and_then(|row| row.parent);
        }
        false
    }

    pub(crate) fn landed(&mut self, held: Holding, landing: Landing, cx: &mut Context<Self>) {
        let op = match (held, landing) {
            (Holding::Resource(address), Landing::Ungrouped) => return self.unfile(address, cx),
            (Holding::Resource(address), Landing::In(level, spot)) => {
                let filing = Filing {
                    address,
                    parent: level.parent(),
                    spot,
                };
                return self.file(vec![filing], cx);
            }
            (Holding::Folder(folder), Landing::In(Holder::Top, spot)) => {
                hierarchy::Op::MoveFolder {
                    folder,
                    parent: None,
                    spot,
                }
            }
            (Holding::Folder(folder), Landing::In(Holder::Folder(into), spot)) => {
                hierarchy::Op::MoveFolder {
                    folder,
                    parent: Some(into),
                    spot,
                }
            }
            _ => return,
        };
        self.send_op(op, cx);
    }
}

fn landing_on_a_folder(folder: u64, level: Holder, unfolded: bool, down: f32) -> Landing {
    let sibling = Child::Folder(folder);
    let inside = Holder::Folder(folder);
    if down < 0.25 {
        return Landing::In(level, Place::Before(sibling));
    }
    if down <= 0.75 {
        return Landing::In(inside, Place::Last);
    }
    match unfolded {
        true => Landing::In(inside, Place::First),
        false => Landing::In(level, Place::After(sibling)),
    }
}

pub(crate) fn mark_on(landing: &Landing, line: &Line) -> Option<Mark> {
    let Landing::In(level, place) = landing else {
        return matches!(line, Line::Head(..)).then_some(Mark::Below);
    };
    let on_this_line = |sibling: &Child| match (sibling, line) {
        (Child::Folder(sibling), Line::Folder { folder, .. }) => sibling == folder,
        (Child::Entry(sibling), Line::Filed { address, .. }) => sibling == address,
        _ => false,
    };
    let into_this_folder = match (level, line) {
        (Holder::Folder(into), Line::Folder { folder, .. }) => into == folder,
        _ => false,
    };
    match place {
        Place::Before(sibling) => on_this_line(sibling).then_some(Mark::Above),
        Place::After(sibling) => on_this_line(sibling).then_some(Mark::Below),
        Place::Last => into_this_folder.then_some(Mark::Inside),
        Place::First => into_this_folder.then_some(Mark::Below),
    }
}

fn as_holder(row: &Placed) -> Holder {
    match row {
        Placed::Folder(folder) => Holder::Folder(folder.id),
        Placed::Entry(entry) => Holder::Entry(entry.address.clone()),
    }
}

fn listed_item(row: &FolderRow) -> (String, String) {
    match row {
        FolderRow::Item(listed) => (listed.item.clone(), listed.title.clone()),
        FolderRow::Folder { path, title, own } => {
            (own.clone().unwrap_or(path.clone()), title.clone())
        }
    }
}

fn listed_address(program: &str, row: &FolderRow) -> Option<String> {
    address(program, &listed_item(row).0)
}
