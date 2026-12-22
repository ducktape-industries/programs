//! Workspace: the network's one hierarchy as the sidebar shows it, the same for everyone, then the
//! reader's own direct rooms; each level unfolded on this device is read live from hierarchy, as is
//! each program's Ungrouped that Resources shows. Dropping a row files it, moves it or unfiles it.
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize};
use hierarchy_contract::{Child, Filing, Parent, Placed, Spot as Place};
use serde::{Deserialize, Serialize};
use view::methods::Submit;
use view::prelude::*;

use crate::resources::{Line, Mark, Picked};
use crate::{Holding, Longer, Mode, Node, Sidebar, shape};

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

/// One level as hierarchy answered it: its rows in order, how many were asked for, whether more
/// sit past them, and the block hierarchy read it at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rows {
    pub(crate) rows: Vec<Row>,
    pub(crate) asked: u32,
    pub(crate) more: bool,
    pub(crate) height: u64,
}

impl Rows {
    fn of(page: hierarchy_contract::PageResponse<Placed>, asked: u32) -> Rows {
        let rows = (page.items.into_iter())
            .map(|placed| match placed {
                Placed::Folder(folder) => Row::Folder(folder),
                Placed::Entry(entry) => Row::Entry(entry.address),
            })
            .collect();
        Rows {
            rows,
            asked,
            more: page.next.is_some(),
            height: page.height,
        }
    }

    fn listed(page: hierarchy_contract::PageResponse<String>, asked: u32) -> Rows {
        Rows {
            asked,
            more: page.next.is_some(),
            height: page.height,
            rows: page.items.into_iter().map(Row::Entry).collect(),
        }
    }

    fn entries(&self) -> Vec<String> {
        (self.rows.iter())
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

/// A level the sidebar reads: its rows, how many it asks for, the rows it showed when it last
/// asked for more, which of its entries hold entries under them, and, at the top, whom hierarchy
/// keeps each of its folders for (a Personal Workspace).
#[derive(Default)]
pub(crate) struct Held {
    pub(crate) rows: Live<Rows>,
    pub(crate) limit: u32,
    pub(crate) before_more: Option<Rows>,
    pub(crate) holds: Live<Vec<(String, bool)>>,
    pub(crate) kept: Live<Vec<(Child, Option<u64>)>>,
}

impl Held {
    pub(crate) fn shown(&self) -> Option<&Rows> {
        self.rows.ready().or(self.before_more.as_ref())
    }

    fn ask_afresh(&mut self) {
        self.before_more = self.shown().cloned();
        self.rows = Live::default();
    }

    fn holds(&self, address: &str) -> bool {
        (self.holds.ready().into_iter().flatten()).any(|(held, holds)| (held == address) & *holds)
    }

    fn lists(&self) -> bool {
        self.shown().is_some_and(|rows| !rows.rows.is_empty())
    }
}

/// Where a dragged line lands in the workspace: in a level of the shared tree at a spot among what
/// sits there, or out of the tree, Ungrouped again.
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
        let mut wanted = BTreeSet::new();
        match self.mode {
            Mode::Workspace => {
                self.wanted_under(&Holder::Top, &mut wanted);
                if self.account.is_some() {
                    self.wanted_under(&Holder::Direct, &mut wanted);
                }
            }
            Mode::Resources => {
                for program in self.programs_unfolded() {
                    let holder = Holder::Ungrouped(program.clone());
                    match self.unfolded.contains(&Node::Ungrouped(program)) {
                        true => self.wanted_under(&holder, &mut wanted),
                        false => {
                            wanted.insert(holder);
                        }
                    }
                }
            }
        }
        self.levels.retain(|holder, _| wanted.contains(holder));
        for holder in wanted {
            let limit = self.limit_of(&holder);
            self.stand_level(holder, limit, cx);
        }
    }

    fn programs_unfolded(&self) -> Vec<String> {
        (self.resource_lines().into_iter())
            .filter_map(|(_, line)| match line {
                Line::Program {
                    program,
                    unfolded: true,
                    ..
                } => Some(program),
                _ => None,
            })
            .collect()
    }

    fn wanted_under(&self, holder: &Holder, wanted: &mut BTreeSet<Holder>) {
        wanted.insert(holder.clone());
        let Some(rows) = self.levels.get(holder).and_then(Held::shown) else {
            return;
        };
        for row in &rows.rows {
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
            for row in &rows.rows {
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

    fn level_ask(&self, holder: &Holder) -> Option<LevelAsk> {
        let page = hierarchy_contract::PageRequest {
            after: None,
            limit: Some(u64::from(self.limit_of(holder))),
        };
        let ask = match holder {
            Holder::Direct => {
                let account = self.account?;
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

    pub(crate) fn stand_level(&mut self, holder: Holder, limit: u32, cx: &mut Context<Self>) {
        let level = self.levels.entry(holder.clone()).or_default();
        if level.limit != limit {
            level.ask_afresh();
            level.limit = limit;
        }
        let Some(ask) = self.level_ask(&holder) else {
            return;
        };
        let (at, read, landed) = (holder.clone(), holder.clone(), holder);
        match ask {
            LevelAsk::Tree(ask) => cx.live_then(
                self,
                move |view| &mut view.levels.entry(at.clone()).or_default().rows,
                ask,
                move |page| Some(Rows::of(page, limit)),
                move |view, cx| view.read_level(read.clone(), cx),
                move |view, cx| view.level_landed(&landed, cx),
            ),
            LevelAsk::Direct(ask) => cx.live_then(
                self,
                move |view| &mut view.levels.entry(at.clone()).or_default().rows,
                ask,
                move |page| Some(Rows::listed(page, limit)),
                move |view, cx| view.read_level(read.clone(), cx),
                move |view, cx| view.level_landed(&landed, cx),
            ),
            LevelAsk::Ungrouped(ask) => cx.live_then(
                self,
                move |view| &mut view.levels.entry(at.clone()).or_default().rows,
                ask,
                move |page| Some(Rows::listed(page, limit)),
                move |view, cx| view.read_level(read.clone(), cx),
                move |view, cx| view.level_landed(&landed, cx),
            ),
        }
    }

    pub(crate) fn stand_again(&mut self, holder: &Holder, cx: &mut Context<Self>) {
        let Some(level) = self.levels.get_mut(holder) else {
            return;
        };
        level.ask_afresh();
        let limit = level.limit;
        self.stand_level(holder.clone(), limit, cx);
    }

    fn read_level(&mut self, holder: Holder, cx: &mut Context<Self>) {
        let Some(ask) = self.level_ask(&holder) else {
            return;
        };
        let limit = self.limit_of(&holder);
        let (at, again, landed) = (holder.clone(), holder.clone(), holder);
        cx.reread_then(
            self,
            move |view| &mut *view.levels.entry(at.clone()).or_default().rows,
            move |_, cx| {
                let host = cx.host().clone();
                async move {
                    match ask {
                        LevelAsk::Tree(ask) => {
                            let page = host.query(ask).await;
                            page.map(|page| Rows::of(page, limit))
                        }
                        LevelAsk::Direct(ask) => {
                            let page = host.query(ask).await;
                            page.map(|page| Rows::listed(page, limit))
                        }
                        LevelAsk::Ungrouped(ask) => {
                            let page = host.query(ask).await;
                            page.map(|page| Rows::listed(page, limit))
                        }
                    }
                }
            },
            move |view, cx| view.read_level(again, cx),
            move |view, cx| view.level_landed(&landed, cx),
        );
    }

    fn level_landed(&mut self, holder: &Holder, cx: &mut Context<Self>) {
        let level = self.levels.get_mut(holder);
        if let Some(level) = level.filter(|level| level.rows.ready().is_some()) {
            level.before_more = None;
        }
        self.stand_holds(holder.clone(), cx);
        self.stand_kept(holder.clone(), cx);
        self.follow_workspace(cx);
        self.ask_titles(cx);
        self.offer_findable(cx);
        cx.notify();
    }

    fn holds_ask(&self, holder: &Holder) -> Option<hierarchy_contract::ask::Holds> {
        let addresses = self.levels.get(holder)?.shown()?.entries();
        (!addresses.is_empty()).then_some(hierarchy_contract::ask::Holds { addresses })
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

    fn kept_ask(&self, holder: &Holder) -> Option<hierarchy_contract::ask::Kept> {
        let top = *holder == Holder::Top;
        if !top {
            return None;
        }
        let children: Vec<Child> = (self.levels.get(holder)?.shown()?.rows.iter())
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
        let (at, read) = (holder.clone(), holder);
        cx.live(
            self,
            move |view| &mut view.levels.entry(at.clone()).or_default().kept,
            ask,
            Some,
            move |view, cx| view.read_kept(read.clone(), cx),
        );
    }

    fn read_kept(&mut self, holder: Holder, cx: &mut Context<Self>) {
        let Some(ask) = self.kept_ask(&holder) else {
            return;
        };
        let (at, again) = (holder.clone(), holder);
        cx.reread(
            self,
            move |view| &mut *view.levels.entry(at.clone()).or_default().kept,
            move |_, cx| {
                let host = cx.host().clone();
                async move { host.query(ask).await }
            },
            move |view, cx| view.read_kept(again, cx),
        );
    }

    fn kept_folder(&self, folder: u64) -> bool {
        let top = self.levels.get(&Holder::Top);
        let kept = top.and_then(|level| level.kept.ready());
        (kept.into_iter().flatten())
            .any(|(child, owner)| (*child == Child::Folder(folder)) & owner.is_some())
    }

    fn kept_at(&self, holder: &Holder, drawn_under: &DrawnUnder) -> bool {
        let mut at = holder.clone();
        loop {
            at = match at {
                Holder::Folder(folder) => {
                    match self.folder_row(folder).and_then(|row| row.parent) {
                        Some(parent) => Holder::Folder(parent),
                        None => return self.kept_folder(folder),
                    }
                }
                Holder::Entry(address) => match drawn_under.get(&Holder::Entry(address)) {
                    Some(level) => level.clone(),
                    None => return false,
                },
                Holder::Top | Holder::Direct | Holder::Ungrouped(_) => return false,
            };
        }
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

    pub(crate) fn workspace_lines(&self) -> Vec<(usize, Line)> {
        let mut lines = Vec::new();
        if let Some(refused) = &self.refused {
            lines.push((0, Line::Refused(refused.clone())));
        }
        let drawn_under = self.drawn_under();
        self.held_lines(&Holder::Top, 0, &drawn_under, &mut lines);
        if self.account.is_some() {
            lines.push((0, Line::Head("direct", "Direct Messages")));
            self.held_lines(&Holder::Direct, 0, &drawn_under, &mut lines);
        }
        if self.unfiles(&drawn_under) {
            lines.push((0, Line::Head("ungrouped", "Move to Ungrouped")));
        }
        lines
    }

    fn unfiles(&self, drawn_under: &DrawnUnder) -> bool {
        let held = self.drag.as_ref().map(|drag| &drag.held);
        let Some(Holding::Resource(address)) = held else {
            return false;
        };
        let level = drawn_under.get(&Holder::Entry(address.clone()));
        level.is_some_and(|level| level.parent().is_some())
    }

    pub(crate) fn ungrouped_lines(
        &self,
        program: &str,
        depth: usize,
        lines: &mut Vec<(usize, Line)>,
    ) {
        let holder = Holder::Ungrouped(program.to_owned());
        if !(self.levels.get(&holder)).is_some_and(Held::lists) {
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
        let level = self.levels.get(&Holder::Ungrouped(item.program.clone()));
        let rows = level.and_then(Held::shown);
        rows.is_some_and(|rows| rows.entries().contains(&at))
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
        let refusal = level.and_then(|level| level.rows.failed());
        let refused = refusal.map(|why| Line::Held(holder.clone(), why.to_string()));
        let reading = || Line::Reading(format!("held-end-{holder:?}"));
        let Some((level, rows)) = level.zip(shown) else {
            lines.push((depth, refused.unwrap_or_else(reading)));
            return;
        };
        for row in &rows.rows {
            let drawn_here = drawn_under.get(&as_holder(row)) == Some(holder);
            if !drawn_here {
                continue;
            }
            match row {
                Row::Folder(folder) => {
                    let inner = Holder::Folder(folder.id);
                    let unfolded = self.opened.contains(&inner);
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
                Row::Entry(address) => self.entry_line(level, address, depth, drawn_under, lines),
            }
        }
        self.naming_line(holder, depth, lines);
        let goes_on = rows.more.then(|| match level.limit > rows.asked {
            true => reading(),
            false => Line::More {
                list: Longer::Held(holder.clone()),
                asked: rows.asked,
            },
        });
        lines.extend(refused.or(goes_on).map(|line| (depth, line)));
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
        self.send_op(hierarchy_contract::Op::File { filings }, cx);
    }

    pub(crate) fn unfile(&mut self, address: String, cx: &mut Context<Self>) {
        let addresses = vec![address];
        self.send_op(hierarchy_contract::Op::Unfile { addresses }, cx);
    }

    pub(crate) fn send_op(&mut self, op: hierarchy_contract::Op, cx: &mut Context<Self>) {
        self.refused = None;
        let asked = cx.host().ask::<Submit<hierarchy_contract::Contract>>(op);
        cx.land(asked, |view, sent, cx| {
            view.refused = view::design::failure(&sent);
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn landing_on(&self, held: &Holding, over: &str, down: f32) -> Option<Landing> {
        if self.mode != Mode::Workspace {
            return None;
        }
        let drawn_under = self.drawn_under();
        let landing = match self.line_of(over)? {
            Line::Folder {
                folder, unfolded, ..
            } => {
                let level = drawn_under.get(&Holder::Folder(folder))?.clone();
                landing_on_a_folder(folder, level, unfolded, down)
            }
            Line::Filed { address, .. } => {
                let level = drawn_under.get(&Holder::Entry(address.clone()))?.clone();
                let sibling = Child::Entry(address);
                match down < 0.5 {
                    true => Landing::In(level, Place::Before(sibling)),
                    false => Landing::In(level, Place::After(sibling)),
                }
            }
            Line::Head("ungrouped", _) => Landing::Ungrouped,
            _ => return None,
        };
        self.takes(held, &landing, &drawn_under).then_some(landing)
    }

    fn takes(&self, held: &Holding, landing: &Landing, drawn_under: &DrawnUnder) -> bool {
        let Landing::In(level, place) = landing else {
            return matches!(held, Holding::Resource(_));
        };
        let in_the_tree = level.parent().is_some();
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
        let a_direct_room = match held {
            Holding::Resource(address) => {
                drawn_under.get(&Holder::Entry(address.clone())) == Some(&Holder::Direct)
            }
            _ => false,
        };
        in_the_tree & !next_to_itself & !where_a_folder_never_goes & !a_direct_room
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
                let Some(parent) = level.parent() else {
                    return;
                };
                let filing = Filing {
                    address,
                    parent,
                    spot,
                };
                return self.file(vec![filing], cx);
            }
            (Holding::Folder(folder), Landing::In(Holder::Top, spot)) => {
                hierarchy_contract::Op::MoveFolder {
                    folder,
                    parent: None,
                    spot,
                }
            }
            (Holding::Folder(folder), Landing::In(Holder::Folder(into), spot)) => {
                hierarchy_contract::Op::MoveFolder {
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
        return matches!(line, Line::Head("ungrouped", _)).then_some(Mark::Below);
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

fn as_holder(row: &Row) -> Holder {
    match row {
        Row::Folder(folder) => Holder::Folder(folder.id),
        Row::Entry(address) => Holder::Entry(address.clone()),
    }
}
