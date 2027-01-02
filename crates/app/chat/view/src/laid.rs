//! The room list as the screen draws it: its rows in order, laid out once all that orders them
//! landed and again only when a room, its place or its order moved. A draw walks no room and builds
//! the rows in sight alone (`ui/sidebar.rs`, `ui/phone/rooms.rs`).
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use chat_contract::Principal;
use view::design::Stood;
use view::motion::Motion;
use view::prelude::*;

use crate::room_list::{FolderLine, Line, Spot};
use crate::rooms_board::Board;
use crate::{ChannelInfo, Chat};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Row {
    Room {
        info: Rc<ChannelInfo>,
        depth: usize,
        gap: bool,
    },
    Folder {
        folder: Rc<FolderLine>,
        gap: bool,
    },
    Direct {
        info: Rc<ChannelInfo>,
        peer: Principal,
    },
}

impl Row {
    pub(crate) fn room(&self) -> Option<&str> {
        match self {
            Row::Room { info, .. } | Row::Direct { info, .. } => Some(&info.channel.id),
            Row::Folder { .. } => None,
        }
    }

    pub(crate) fn folder(&self) -> Option<u64> {
        match self {
            Row::Folder { folder, .. } => Some(folder.id),
            Row::Room { .. } | Row::Direct { .. } => None,
        }
    }

    pub(crate) fn spot(&self) -> Spot {
        match self {
            Row::Room { info, .. } | Row::Direct { info, .. } => {
                Spot::Room(info.channel.id.clone())
            }
            Row::Folder { folder, .. } => Spot::Folder(folder.id),
        }
    }
}

/// What the list draws, line by line: the rows, the head over them, the direct messages' head among
/// them and the foot under them.
pub(crate) enum Drawn<'a> {
    Head,
    Row(usize, &'a Row),
    DirectsHead,
    Foot,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Rows {
    pub(crate) rows: Vec<Row>,
    pub(crate) channels: usize,
    directs_at: usize,
}

impl Rows {
    pub(crate) fn line(&self, index: usize) -> Drawn<'_> {
        let Some(under_the_head) = index.checked_sub(1) else {
            return Drawn::Head;
        };
        if under_the_head == self.directs_at {
            return Drawn::DirectsHead;
        }
        let row = under_the_head - usize::from(under_the_head > self.directs_at);
        (self.rows.get(row)).map_or(Drawn::Foot, |held| Drawn::Row(row, held))
    }

    pub(crate) fn line_of(&self, row: usize) -> usize {
        1 + row + usize::from(row >= self.directs_at)
    }

    pub(crate) fn directs(&self) -> usize {
        self.rows.len() - self.directs_at
    }

    fn lines(&self) -> usize {
        self.rows.len() + 3
    }

    fn spots(&self) -> impl Iterator<Item = Spot> + '_ {
        self.rows.iter().map(Row::spot)
    }
}

pub(crate) struct Laid {
    pub(crate) lines: ListState,
    rows: Option<Rc<Rows>>,
    board: Option<Rc<Board>>,
    channels: Rc<Vec<String>>,
    unmet: Vec<String>,
    rooms: u64,
    asked: Option<u64>,
    has_order_moved: bool,
    has_board_moved: bool,
    /// Whether rows may have moved while no list was drawn: those stand where they are at once.
    is_behind: bool,
    came: RefCell<HashMap<Spot, usize>>,
    stood: RefCell<Stood>,
}

impl Default for Laid {
    fn default() -> Self {
        Self {
            lines: ListState::new(Rows::default().lines(), ListAlignment::Top, px(0.)),
            rows: None,
            board: None,
            channels: Rc::default(),
            unmet: Vec::new(),
            rooms: 0,
            asked: None,
            has_order_moved: false,
            has_board_moved: false,
            is_behind: true,
            came: RefCell::default(),
            stood: RefCell::default(),
        }
    }
}

impl Laid {
    /// Which rooms are listed moved, and with them what their order is asked of.
    fn rooms_moved(&mut self) {
        self.rooms += 1;
    }

    fn order_moved(&mut self) {
        self.has_order_moved = true;
    }

    pub(crate) fn rooms(&self) -> u64 {
        self.rooms
    }

    pub(crate) fn is_laid(&self) -> bool {
        self.rows.is_some()
    }

    pub(crate) fn board(&self) -> Option<Rc<Board>> {
        self.board.clone()
    }

    /// What picks the board's first rooms moved, and nothing the list is drawn by. The board stands as
    /// it is until the next is laid out.
    pub(crate) fn board_moved(&mut self) {
        self.has_board_moved = true;
    }

    pub(crate) fn channels(&self) -> Rc<Vec<String>> {
        self.channels.clone()
    }

    /// The rows as this draw shows them, none before they are first laid out.
    pub(crate) fn drawn(&self, cx: &App) -> Option<Rc<Rows>> {
        let stood = self.stood.borrow_mut().until(cx);
        if !stood {
            self.came.borrow_mut().clear();
        }
        self.rows.clone()
    }

    /// The direct messages' head slides as the rows around it do. Under the placeholders it stands at
    /// no place of its own, so nothing slides from there.
    pub(crate) fn directs_head_moves(&self) -> Motion {
        match self.is_laid() {
            true => slides_as("directs-head", None, design::slides()),
            false => Motion::default(),
        }
    }

    /// Where this row stands among those that came last while the list was drawn.
    pub(crate) fn came(&self, row: &Row) -> Option<usize> {
        self.came.borrow().get(&row.spot()).copied()
    }

    fn lay(&mut self, now: Rows) {
        if let Some(before) = self.rows.as_ref().filter(|_| !self.is_behind) {
            let before: HashSet<Spot> = before.spots().collect();
            let new = now.spots().filter(|spot| !before.contains(spot));
            let came: HashMap<Spot, usize> = new.zip(0..).collect();
            if !came.is_empty() {
                self.came.replace(came);
            }
        }
        let (held, lines) = (self.lines.item_count(), now.lines());
        self.lines
            .splice(held.min(lines)..held, lines.saturating_sub(held));
        self.rows = Some(Rc::new(now));
        self.has_board_moved = true;
        self.has_order_moved = false;
    }
}

pub(crate) fn is_coming<T>(read: &Loadable<T>) -> bool {
    matches!(read, Loadable::Loading(_) | Loadable::Reloading(..))
}

/// `rests`, for a row that slides to its new place in the list from the one it had: the list files
/// its lines by their place, and a row is found again by the name it moves under.
/// New rows appear in order once the others have slid out of their way.
pub(crate) fn slides_as(row: &str, turn: Option<usize>, rests: Motion) -> Motion {
    let mut motion = design::appears_in_turn(turn, rests);
    if let Some(moves) = motion.moves.as_mut() {
        moves.name = Some(format!("chat-list/{row}"));
        if let Some(enter) = motion.enter.as_mut() {
            enter.timing.delay_ms += moves.timing.delay_ms + moves.timing.duration_ms;
        }
    }
    motion
}

impl Chat {
    pub(crate) fn rooms_moved(&mut self, cx: &mut Context<Self>) {
        self.laid.rooms_moved();
        cx.notify();
    }

    /// What orders the rows moved or landed. One that landed as it was is told too: the rows
    /// waited for it.
    pub(crate) fn order_moved(&mut self, cx: &mut Context<Self>) {
        self.laid.order_moved();
        cx.notify();
    }

    pub(crate) fn settle_list(&mut self, cx: &mut Context<Self>) {
        let (is_on_screen, drops_rooms) = (self.shows_the_list(), self.drops_rooms(cx));
        if !is_on_screen {
            self.laid.is_behind = true;
        }
        let reads = (is_on_screen | drops_rooms) & self.channels.ready().is_some();
        if !reads {
            return;
        }
        if drops_rooms & self.channels_spoken.times().is_none() {
            self.channels_spoken.seek();
        }
        if self.laid.asked != Some(self.laid.rooms) {
            self.laid.asked = Some(self.laid.rooms);
            self.laid.channels = Rc::new(self.listed_channels());
            self.laid.order_moved();
            self.ask_when_spoken(cx);
            self.ask_where_filed(cx);
        }
        if self.is_order_known() {
            let moved = self.laid.has_order_moved | self.met_someone();
            if moved {
                self.laid.unmet = self.unmet();
                let rows = self.rows();
                self.laid.lay(rows);
            }
            let open = self.room_id();
            let is_for_it = (self.laid.board.as_ref()).is_some_and(|board| board.is_for(&open));
            if drops_rooms & (self.laid.has_board_moved | !is_for_it) {
                self.laid.board = Some(Rc::new(self.board(open)));
                self.laid.has_board_moved = false;
            }
            self.laid.is_behind = !is_on_screen;
        }
        #[cfg(test)]
        self.stands_as_laid();
    }

    fn is_order_known(&self) -> bool {
        self.is_filed() & !is_coming(&self.spoken)
    }

    fn unmet(&self) -> Vec<String> {
        let directs = self.channels.ready().into_iter().flatten();
        let directs = directs.map(|info| &info.channel.id);
        let directs = directs.filter(|id| chat_contract::is_direct(id));
        directs
            .filter(|id| !self.knows_the_peer_of(id))
            .cloned()
            .collect()
    }

    fn met_someone(&self) -> bool {
        let mut unmet = self.laid.unmet.iter();
        unmet.any(|id| self.knows_the_peer_of(id))
    }

    fn knows_the_peer_of(&self, room: &str) -> bool {
        let peer = |mine| crate::names::direct_peer_of(self.names(), mine, room);
        self.my_account().and_then(peer).is_some()
    }

    fn rows(&self) -> Rows {
        let list = self.room_list();
        let lines = self.lines(&list.channels);
        let gaps = design::sidebar_gaps(lines.iter().map(|line| match line {
            Line::Room { depth, .. } => (*depth, false),
            Line::Folder(_) => (0, true),
        }));
        let owned = |info: &ChannelInfo| Rc::new(info.clone());
        let mut rows: Vec<Row> = (lines.into_iter().zip(gaps))
            .map(|(line, gap)| match line {
                Line::Room { info, depth } => Row::Room {
                    info: owned(info),
                    depth,
                    gap,
                },
                Line::Folder(folder) => Row::Folder {
                    folder: Rc::new(folder),
                    gap,
                },
            })
            .collect();
        let directs_at = rows.len();
        rows.extend(list.dms.into_iter().map(|dm| Row::Direct {
            info: owned(dm.info),
            peer: dm.peer,
        }));
        Rows {
            rows,
            channels: list.channels.len(),
            directs_at,
        }
    }

    #[cfg(test)]
    fn stands_as_laid(&self) {
        let laid = self.laid.rows.as_ref().filter(|_| self.is_order_known());
        if let Some(laid) = laid {
            assert_eq!(**laid, self.rows(), "what moved the list told it so");
        }
        let board = self.laid.board.as_ref().filter(|_| self.is_order_known());
        let board = board.filter(|board| board.is_for(&self.room_id()));
        let has_moved = self.laid.has_order_moved | self.laid.has_board_moved;
        if let Some(board) = board.filter(|_| !has_moved) {
            assert_eq!(
                **board,
                self.board(self.room_id()),
                "what moved the board told it so"
            );
        }
    }
}
