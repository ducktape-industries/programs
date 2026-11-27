//! The rooms both lists draw, as one tree: every channel its room's rules list for the reader,
//! under the folders a `/` in a name files, in the reader's order, then their direct rooms newest
//! first.
use std::collections::BTreeMap;

use crate::ChannelInfo;
use chat::Principal;
use view::Point;
use view::prelude::*;
use view::wire;

use crate::Chat;
use crate::names::NO_NAMES;
pub(crate) use crate::rooms::{DmEntry, Entry, RoomList, segments};
use crate::rooms::{Node, Tree, held, newest};

// A row of the desktop's list the arrows stand on: a room, or a folder,
// with the channel named as the folder, which its row opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    Room(String),
    Folder { path: String, own: Option<String> },
}

impl Spot {
    pub(crate) fn entry(&self) -> Entry {
        match self {
            Spot::Room(room) => Entry::Room(room.clone()),
            Spot::Folder { path, .. } => Entry::Folder(path.clone()),
        }
    }

    // the room the row opens: none for a folder alone
    pub(crate) fn room(&self) -> Option<&str> {
        match self {
            Spot::Room(room) => Some(room),
            Spot::Folder { own, .. } => own.as_deref(),
        }
    }
}

fn folder_at(spots: &[Spot], path: &str) -> Option<usize> {
    spots
        .iter()
        .position(|spot| matches!(spot, Spot::Folder { path: held, .. } if held == path))
}

// A line of the channel list as drawn: a channel, or a folder's row.
pub(crate) enum Line<'a> {
    Room { info: &'a ChannelInfo, depth: usize },
    Folder(FolderLine<'a>),
}

impl Line<'_> {
    // what the reader's order names the line by
    pub(crate) fn entry(&self) -> Entry {
        match self {
            Line::Room { info, .. } => Entry::Room(info.channel.id.clone()),
            Line::Folder(folder) => Entry::Folder(folder.path.clone()),
        }
    }

    pub(crate) fn spot(&self) -> Spot {
        match self {
            Line::Room { info, .. } => Spot::Room(info.channel.id.clone()),
            Line::Folder(folder) => Spot::Folder {
                path: folder.path.clone(),
                own: folder.own.map(|own| own.channel.id.clone()),
            },
        }
    }
}

// A folder's row: its path (its parts joined by `/`), its last part, the
// channel named as it, how deep it sits, and while it is closed how many
// rooms inside are unread.
pub(crate) struct FolderLine<'a> {
    pub path: String,
    pub name: &'a str,
    pub own: Option<&'a ChannelInfo>,
    pub depth: usize,
    pub open: bool,
    pub unread: usize,
}

// What the create form's name field asks once `change` landed, `had` its folder chip before it:
// while none is chipped, the text before a `/` just typed or pasted becomes the chip, an atomic span
// at the field's start (`wire::CHIP`); the chip deleted whole with nothing in its place (Backspace
// right after it) comes back as its text without the `/`; anything else asks nothing.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Chip {
    Leave,
    Make { end: usize, id: String },
    Unmake { text: String },
}

pub(crate) fn chip(change: &wire::TextChange, had: Option<&str>) -> Chip {
    let Some(edit) = change.edit else {
        return Chip::Leave;
    };
    if chipped(change).is_some() {
        return Chip::Leave;
    }
    let (start, end) = (edit.range.start as usize, edit.range.end as usize);
    let removed = start == 0 && edit.len == 0;
    if let Some(had) = had.filter(|had| removed && end == had.len()) {
        let text = had.strip_suffix('/').unwrap_or(had);
        return Chip::Unmake {
            text: text.to_owned(),
        };
    }
    let Some(slash) = change.text.find('/') else {
        return Chip::Leave;
    };
    let folder = change.text[..slash].trim();
    let typed = (start..start + edit.len as usize).contains(&slash);
    match typed && !folder.is_empty() {
        true => Chip::Make {
            end: slash + 1,
            id: format!("{}{folder}", wire::CHIP),
        },
        false => Chip::Leave,
    }
}

// The text of the folder chip `change` holds, if any.
pub(crate) fn chipped(change: &wire::TextChange) -> Option<&str> {
    let token = change
        .tokens
        .iter()
        .find(|token| token.id.starts_with(wire::CHIP))?;
    change.text.get(token.range.range())
}

// What a channel's row says: inside a folder, its name after the folder.
pub(crate) fn label(name: &str) -> &str {
    match segments(name).as_slice() {
        [_, .., last] => last,
        _ => name,
    }
}

// The channels as their names file them, in the list's order: a folder
// stands where its first channel would.
impl<'a> Tree<'a> {
    // the entries of the level that holds `entry`, as drawn
    fn level(&self, entry: &Entry) -> Option<Vec<Entry>> {
        let folders = self.folders.iter().map(|folder| &folder.nodes);
        std::iter::once(&self.top)
            .chain(folders)
            .map(|nodes| {
                nodes
                    .iter()
                    .map(|node| self.entry(node))
                    .collect::<Vec<_>>()
            })
            .find(|level| level.contains(entry))
    }

    // `nodes` as lines `depth` folders deep, a closed folder's left out
    fn lines(
        &self,
        nodes: &[Node<'a>],
        depth: usize,
        open: &dyn Fn(&str) -> bool,
        unread: &dyn Fn(&ChannelInfo) -> bool,
        lines: &mut Vec<Line<'a>>,
    ) {
        for node in nodes {
            let folder = match *node {
                Node::Room(info) => {
                    lines.push(Line::Room { info, depth });
                    continue;
                }
                Node::Folder(at) => &self.folders[at],
            };
            let opened = open(&folder.path);
            let hidden = match opened {
                true => 0,
                false => {
                    let inside = self.rooms(&folder.nodes);
                    inside.into_iter().filter(|&info| unread(info)).count()
                }
            };
            lines.push(Line::Folder(FolderLine {
                path: folder.path.clone(),
                name: folder.name,
                own: folder.own,
                depth,
                open: opened,
                unread: hidden,
            }));
            if opened {
                self.lines(&folder.nodes, depth + 1, open, unread, lines);
            }
        }
    }
}

pub(crate) fn moved(order: &[Entry], level: &[Entry], from: usize, to: usize) -> Vec<Entry> {
    let mut order = order.to_vec();
    let unnamed: Vec<Entry> = level
        .iter()
        .filter(|entry| !order.contains(entry))
        .cloned()
        .collect();
    let first = order
        .iter()
        .position(|entry| level.contains(entry))
        .unwrap_or(order.len());
    order.splice(first..first, unnamed);
    let mut drawn = level.to_vec();
    let entry = drawn.remove(from);
    drawn.insert(to.min(drawn.len()), entry.clone());
    order.retain(|held| *held != entry);
    let neighbour = match to.checked_sub(1) {
        Some(before) => drawn.get(before).map(|held| (held, 1)),
        None => drawn.get(1).map(|held| (held, 0)),
    };
    let at = neighbour.and_then(|(held, past)| {
        let at = order.iter().position(|listed| listed == held);
        at.map(|at| at + past)
    });
    order.insert(at.unwrap_or(order.len()), entry);
    order
}

// Where layout put each channel row of the sidebar.
pub(crate) type Drawn = BTreeMap<Entry, Bounds<Pixels>>;

// A sidebar row held down: the row, and the row of its level it lands on once let go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Drag {
    pub entry: Entry,
    pub onto: Option<Entry>,
}

pub(crate) struct DmChoice {
    pub peer: Principal,
    pub name: String,
    pub agent: bool,
}

impl DmChoice {
    fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.name.to_lowercase().contains(query)
            || crate::names::peer_key(&self.peer).contains(query)
    }
}

impl Chat {
    pub(crate) fn room_list(&self) -> RoomList<'_> {
        let mut list = self.held_rooms();
        self.dm_heads.newest_first(&mut list.dms);
        list
    }

    fn listed_for_me(&self, info: &ChannelInfo) -> bool {
        let Some(seats) = &self.seated else {
            return true;
        };
        let open = (self.room.as_ref()).is_some_and(|room| room.id == info.channel.id);
        seats.contains(&info.channel.id) || open || self.meant_unread(info)
    }

    // `channels` as the list draws them: each under the folders its name
    // gives, in the reader's order, a closed folder's rooms left out
    pub(crate) fn lines<'a>(&self, channels: &[&'a ChannelInfo]) -> Vec<Line<'a>> {
        let mut tree = Tree::of(channels);
        tree.arrange(&self.order);
        let mut lines = Vec::new();
        let unread = |info: &ChannelInfo| self.unread(info);
        let open = |path: &str| !self.closed_folders.contains(path);
        tree.lines(&tree.top, 0, &open, &unread, &mut lines);
        lines
    }

    // The entries of the level of the lists that holds `entry`, as drawn: none for a direct room.
    pub(crate) fn level(&self, entry: &Entry) -> Option<Vec<Entry>> {
        let landed = self
            .order_key()
            .is_some_and(|key| self.order_kept.as_ref() == Some(&key));
        if !landed {
            return None;
        }
        let list = self.held_rooms();
        let mut tree = Tree::of(&list.channels);
        tree.arrange(&self.order);
        tree.level(entry)
    }

    // Whether `entry` has a place before it and after it in its level.
    pub(crate) fn steps(&self, entry: &Entry) -> (bool, bool) {
        let Some(level) = self.level(entry) else {
            return (false, false);
        };
        let at = level.iter().position(|held| held == entry);
        at.map_or((false, false), |at| (at > 0, at + 1 < level.len()))
    }

    // `entry` one place up or down its level.
    pub(crate) fn step(&mut self, entry: &Entry, up: bool, cx: &mut Context<Self>) {
        let Some(at) = self
            .level(entry)
            .and_then(|level| level.iter().position(|held| held == entry))
        else {
            return;
        };
        let to = match up {
            true => at.checked_sub(1),
            false => Some(at + 1),
        };
        if let Some(to) = to {
            self.place(entry, to, cx);
        }
    }

    // `entry` put at `to` in its level, and the reader's whole order written.
    pub(crate) fn place(&mut self, entry: &Entry, to: usize, cx: &mut Context<Self>) {
        let Some(level) = self.level(entry) else {
            return;
        };
        let Some(from) = level.iter().position(|held| held == entry) else {
            return;
        };
        if from == to || to >= level.len() {
            return;
        }
        self.order = moved(&self.order, &level, from, to);
        cx.notify();
        self.save_order(cx);
    }

    // The row under `at`, of the rows `drawn` now.
    fn row_at(&self, at: Point<Pixels>, drawn: &[Entry]) -> Option<Entry> {
        let under = |entry: &&Entry| {
            let bounds = self.drawn_rows.get(*entry);
            bounds.is_some_and(|bounds| bounds.contains(&at))
        };
        drawn.iter().find(under).cloned()
    }

    // A left press on the channel rows: the row under it is held.
    pub(crate) fn hold_row(&mut self, at: Point<Pixels>, drawn: &[Entry]) {
        self.drag = self
            .row_at(at, drawn)
            .map(|entry| Drag { entry, onto: None });
    }

    // The pointer moved while a row is held: over another row of its level, that row is where it
    // lands; over itself or another level, nowhere; between rows, where it was.
    pub(crate) fn drag_row(&mut self, at: Point<Pixels>, drawn: &[Entry], cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else {
            return;
        };
        let Some(over) = self.row_at(at, drawn) else {
            return;
        };
        let level = self.level(&drag.entry).unwrap_or_default();
        let onto = (over != drag.entry && level.contains(&over)).then_some(over);
        if let Some(drag) = self.drag.as_mut().filter(|drag| drag.onto != onto) {
            drag.onto = onto;
            cx.notify();
        }
    }

    // Let go: a row held and dragged onto another of its level takes that row's place.
    pub(crate) fn drop_row(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        cx.notify();
        let Drag {
            entry,
            onto: Some(onto),
        } = drag
        else {
            return;
        };
        let level = self.level(&entry).unwrap_or_default();
        if let Some(to) = level.iter().position(|held| *held == onto) {
            self.place(&entry, to, cx);
        }
    }

    pub(crate) fn put_down(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    // The sidebar row of `entry` was laid out at `bounds`.
    pub(crate) fn drawn_row(&mut self, entry: Entry, bounds: Bounds<Pixels>) {
        self.drawn_rows.insert(entry, bounds);
    }

    // Where the held row lands on `entry`'s row: after it (`true`) when it comes from above.
    pub(crate) fn landing(&self, entry: &Entry) -> Option<bool> {
        let drag = self.drag.as_ref()?;
        if drag.onto.as_ref() != Some(entry) {
            return None;
        }
        let level = self.level(entry)?;
        let at = |entry: &Entry| level.iter().position(|held| held == entry);
        Some(at(&drag.entry)? < at(entry)?)
    }

    // The folder at `path` opened or closed, and kept so on the device.
    pub(crate) fn fold(&mut self, path: &str, open: bool, cx: &mut Context<Self>) {
        let moved = match open {
            true => self.closed_folders.remove(path),
            false => self.closed_folders.insert(path.to_owned()),
        };
        if moved {
            self.save_folders(cx);
        }
    }

    pub(crate) fn toggle_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        let open = self.closed_folders.contains(path);
        self.fold(path, open, cx);
    }

    // A press on the row at `spot`: its room opens, or a folder alone opens
    // or closes.
    pub(crate) fn press_spot(&mut self, spot: &Spot, cx: &mut Context<Self>) {
        match spot {
            Spot::Folder { path, own: None } => self.toggle_folder(path, cx),
            Spot::Folder {
                own: Some(room), ..
            }
            | Spot::Room(room) => self.choose(room.clone(), cx),
        }
    }

    fn held_rooms(&self) -> RoomList<'_> {
        let names = self.names.ready().unwrap_or(&NO_NAMES);
        let channels = self.channels.ready().into_iter().flatten();
        held(
            channels,
            |info| self.listed_for_me(info),
            self.my_account(),
            names,
        )
    }

    pub(crate) fn settle_dm_heads(&mut self, cx: &mut Context<Self>) {
        let Some(mine) = self.my_account() else {
            return;
        };
        let channels = self.channels.ready().into_iter().flatten();
        let moved = self.dm_heads.moved(mine, channels);
        let viewer = self.viewer();
        for (id, seq) in moved {
            let read = newest(cx.host(), id.clone(), seq, viewer.clone());
            let landing = id.clone();
            let task = cx.land(read, move |chat, time, cx| match time {
                Ok(time) => {
                    if chat.dm_heads.landed(&landing, seq, time) {
                        cx.notify();
                    }
                }
                Err(refusal) => {
                    chat.dm_heads.landed(&landing, seq, None);
                    cx.log_refused("a direct room's newest message", &refusal);
                }
            });
            self.dm_heads.reading(&id, seq, task);
        }
    }

    pub(crate) fn dm_choices(&self, query: &str) -> Vec<DmChoice> {
        let (Some(mine), Some(names)) = (self.my_account(), self.names.ready()) else {
            return Vec::new();
        };
        let query = query.trim().to_lowercase();
        let accounts = (names.people())
            .filter(|peer| *peer != mine)
            .map(Principal::Account);
        let foreigners = names.foreigners().map(Principal::Account);
        let peers = view::keyed(accounts.chain(foreigners), crate::names::peer_key);
        let mut choices: Vec<DmChoice> = peers
            .map(|(_, peer)| DmChoice {
                name: names.member(&peer),
                agent: crate::message::agent(names, &peer),
                peer,
            })
            .filter(|choice| choice.matches(&query))
            .collect();
        choices.sort_by_key(|choice| {
            let key = crate::names::peer_key(&choice.peer);
            (choice.name.to_lowercase(), key)
        });
        choices
    }

    pub(crate) fn begin_dm(&mut self) {
        self.dm_pick.get_or_insert_default();
    }

    pub(crate) fn open_dm(&mut self, peer: Principal, cx: &mut Context<Self>) {
        let names = self.names.ready().unwrap_or(&NO_NAMES);
        let Some(room) =
            (self.my_account()).and_then(|mine| crate::names::direct_room(names, mine, &peer))
        else {
            return;
        };
        self.dm_pick = None;
        self.choose(room, cx);
    }

    pub(crate) fn open_first_dm(&mut self, cx: &mut Context<Self>) {
        let first = self
            .dm_pick
            .as_ref()
            .map(|pick| self.dm_choices(&pick.query.text()))
            .and_then(|choices| choices.first().map(|choice| choice.peer.clone()));
        let Some(peer) = first else {
            return;
        };
        self.open_dm(peer, cx);
    }

    /// The row the room list's arrows are on: where they were left, else
    /// the open room, else the first.
    pub(crate) fn rooms_at(&self, spots: &[Spot]) -> usize {
        let open = self.room.as_ref().map(|room| Spot::Room(room.id.clone()));
        let Some(spot) = self.rooms_cursor.as_ref().or(open.as_ref()) else {
            return 0;
        };
        let at = |room: &str| spots.iter().position(|listed| listed.room() == Some(room));
        let row = match spot {
            Spot::Folder { path, .. } => folder_at(spots, path),
            // a room a closed folder hides hands its row to that folder
            Spot::Room(id) => at(id)
                .or_else(|| self.folding(id, spots))
                .or_else(|| self.in_place_of(id, &at)),
        };
        row.unwrap_or(0)
    }

    // the row of the innermost folder drawn that holds the channel `id`
    fn folding(&self, id: &str, spots: &[Spot]) -> Option<usize> {
        let parts = segments(&self.info(id)?.channel.name);
        (1..parts.len()).rev().find_map(|end| {
            let path = parts[..end].join("/");
            folder_at(spots, &path)
        })
    }

    // A room the list leaves out (an archived channel) hands its row to the
    // next listed channel after it in the program's order, else to the last
    // one before it.
    fn in_place_of(&self, id: &str, at: &impl Fn(&str) -> Option<usize>) -> Option<usize> {
        let channels: Vec<&str> = self
            .channels
            .ready()?
            .iter()
            .map(|info| info.channel.id.as_str())
            .filter(|room| !chat::is_direct(room))
            .collect();
        let place = channels.iter().position(|room| *room == id)?;
        let (before, after) = channels.split_at(place);
        let next = after.iter().copied().find_map(at);
        let last = || before.iter().rev().copied().find_map(at);
        next.or_else(last)
    }
}
