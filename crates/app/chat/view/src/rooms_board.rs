//! The rooms under the open room's name. While Full-width messages is on, a room's header under a
//! pointer names the rooms with new messages, and its name drops the reader's rooms over the
//! conversation, a shelf for each workspace folder (`ui/rooms_board.rs`): the ones last spoken in, and
//! every one of them at a press.
use std::cmp::Reverse;
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use chat_contract::Principal;
use view::prelude::*;

use crate::room_list::Group;
use crate::{ChannelInfo, Chat, words};

pub(crate) const LIST: &str = "chat-rooms-board-list";
/// How many rooms the board shows before a person asks for all of them.
const FIRST_ROOMS: usize = 24;

#[derive(Default)]
pub(crate) struct RoomsBoard {
    pub(crate) is_open: bool,
    pub(crate) shows_every_room: bool,
    /// the header it drops from, once that is laid out
    pub(crate) under: Option<Bounds<Pixels>>,
    /// the room the arrows went to since it opened
    walked_to: Option<String>,
}

/// A room on a shelf, with whom it is where it is a direct one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shelved {
    pub(crate) info: Rc<ChannelInfo>,
    pub(crate) peer: Option<Principal>,
}

impl Shelved {
    pub(crate) fn id(&self) -> &str {
        &self.info.channel.id
    }
}

/// What a shelf goes by. A board stands as its reader changes the language, so of the view's own words it
/// keeps which they are, and they are said as they are drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ShelfName {
    Folders(String),
    Own(Words),
}

impl ShelfName {
    pub(crate) fn said(&self) -> String {
        match self {
            ShelfName::Folders(name) => name.clone(),
            ShelfName::Own(words) => words.said().to_owned(),
        }
    }
}

/// The rooms of one workspace folder under its name and those of the folders over it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shelf {
    pub(crate) name: ShelfName,
    pub(crate) rooms: Vec<Shelved>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Shelves(pub(crate) Vec<Shelf>);

impl Shelves {
    pub(crate) fn rooms(&self) -> impl Iterator<Item = &Shelved> {
        self.0.iter().flat_map(|shelf| &shelf.rooms)
    }

    pub(crate) fn columns(&self, most: usize) -> Vec<Column> {
        let rooms: Vec<usize> = self.0.iter().map(|shelf| shelf.rooms.len()).collect();
        columns(&rooms, most)
    }

    /// `rooms` alone, each where it stands among all of them.
    fn only(&self, rooms: &HashSet<&str>) -> Shelves {
        let kept = self.0.iter().map(|shelf| {
            let of_it = shelf.rooms.iter().filter(|room| rooms.contains(room.id()));
            Shelf {
                name: shelf.name.clone(),
                rooms: of_it.cloned().collect(),
            }
        });
        Shelves(kept.filter(|shelf| !shelf.rooms.is_empty()).collect())
    }
}

/// The reader's list as the board shows it while `open` is the room it drops from.
#[derive(Debug, PartialEq)]
pub(crate) struct Board {
    open: String,
    pub(crate) every: Rc<Shelves>,
    /// The rooms it opens with, `None` before it is known when each was last spoken in.
    pub(crate) first: Option<Rc<Shelves>>,
    pub(crate) unread: Vec<Shelved>,
}

impl Board {
    pub(crate) fn is_for(&self, open: &str) -> bool {
        self.open == open
    }

    /// How many rooms there are, where the board opens with fewer.
    pub(crate) fn holds_more(&self) -> Option<usize> {
        let (first, every) = (self.first.as_ref()?.rooms(), self.every.rooms().count());
        (first.count() < every).then_some(every)
    }
}

/// The part of a shelf that stands in one column: which of its rooms.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stretch {
    pub(crate) shelf: usize,
    pub(crate) rooms: Range<usize>,
}

pub(crate) type Column = Vec<Stretch>;

const INBOX_LINES: usize = 1;
const NAME_LINES: usize = 1;
const GAP_LINES: usize = 1;
/// A shelf that alone is this many times an even share of the lines goes on in the next column.
const SHARES_THAT_CUT_A_SHELF: usize = 2;
const LEAST_ROOMS_UNDER_A_NAME: usize = 2;

/// Shelves of `rooms` rooms each, in order, down the fewest lines that `most` columns hold them in,
/// the first of them under the inbox.
fn columns(rooms: &[usize], most: usize) -> Vec<Column> {
    let named = rooms.iter().map(|rooms| NAME_LINES + rooms);
    let lines = INBOX_LINES + named.clone().map(|lines| GAP_LINES + lines).sum::<usize>();
    let share = lines.div_ceil(most.max(1));
    let is_whole = |lines: &usize| *lines < share * SHARES_THAT_CUT_A_SHELF;
    let first = named.clone().take(1).filter(is_whole);
    let under_the_inbox = first.map(|lines| INBOX_LINES + GAP_LINES + lines);
    let kept_whole = named.filter(is_whole).chain(under_the_inbox);
    let least_of_a_cut = INBOX_LINES + GAP_LINES + NAME_LINES + LEAST_ROOMS_UNDER_A_NAME;
    let least = kept_whole.fold(share.max(least_of_a_cut), usize::max);
    let mut fit = (least..lines).map(|tall| filled(rooms, tall));
    fit.find(|columns| columns.len() <= most)
        .unwrap_or_else(|| filled(rooms, lines.max(least)))
}

fn filled(rooms: &[usize], tall: usize) -> Vec<Column> {
    let mut columns = vec![Column::new()];
    let mut used = INBOX_LINES;
    for (shelf, &rooms) in rooms.iter().enumerate() {
        let is_cut = NAME_LINES + rooms > tall;
        let least = match is_cut {
            true => LEAST_ROOMS_UNDER_A_NAME,
            false => rooms,
        };
        let starts_here = used + GAP_LINES + NAME_LINES + least <= tall;
        if starts_here {
            used += GAP_LINES + NAME_LINES;
        } else {
            columns.push(Column::new());
            used = NAME_LINES;
        }
        let mut from = 0;
        loop {
            let to = rooms.min(from + tall - used);
            used += to - from;
            if let Some(column) = columns.last_mut() {
                column.push(Stretch {
                    shelf,
                    rooms: from..to,
                });
            }
            if to == rooms {
                break;
            }
            from = to;
            columns.push(Column::new());
            used = 0;
        }
    }
    columns
}

/// The room `by` columns over from the one at `at`, as far down its column as that is.
pub(crate) fn across(columns: &[Column], at: usize, by: isize) -> usize {
    let held = |column: &Column| {
        column
            .iter()
            .map(|stretch| stretch.rooms.len())
            .sum::<usize>()
    };
    let held: Vec<usize> = columns.iter().map(held).filter(|held| *held > 0).collect();
    let mut over = 0;
    for (column, rooms) in held.iter().enumerate() {
        if at < over + rooms {
            let next = column.checked_add_signed(by);
            let Some(next) = next.filter(|next| *next < held.len()) else {
                return at;
            };
            let first: usize = held[..next].iter().sum();
            return first + (at - over).min(held[next] - 1);
        }
        over += rooms;
    }
    at
}

impl Chat {
    /// Whether the open room's name drops the reader's rooms.
    pub(crate) fn drops_rooms(&self, cx: &App) -> bool {
        let room = self.room.as_ref().filter(|_| !self.inbox_open);
        let shows_a_room = room.is_some_and(|room| crate::place::is_room(&room.id));
        let is_a_window = !self.framed & !self.inline & !self.titled & !cx.touch();
        shows_a_room & is_a_window && self.draws_full_width(cx)
    }

    pub(crate) fn settle_rooms_board(&mut self, cx: &mut Context<Self>) {
        let hangs_from_nothing = self.rooms_board.is_open && !self.drops_rooms(cx);
        if hangs_from_nothing {
            self.fold_rooms_board(cx);
        }
    }

    pub(crate) fn turn_rooms_board(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rooms_board.is_open = !self.rooms_board.is_open;
        self.rooms_board.shows_every_room = false;
        self.rooms_board.walked_to = None;
        if self.rooms_board.is_open {
            self.channels_spoken.seek();
            window.focus(LIST);
        }
        cx.notify();
    }

    pub(crate) fn turn_every_room(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rooms_board.shows_every_room = !self.rooms_board.shows_every_room;
        self.rooms_board.walked_to = None;
        window.focus(LIST);
        cx.notify();
    }

    pub(crate) fn fold_rooms_board(&mut self, cx: &mut Context<Self>) {
        self.rooms_board.is_open = false;
        cx.notify();
    }

    pub(crate) fn header_placed(&mut self, header: Bounds<Pixels>, cx: &mut Context<Self>) {
        self.rooms_board.under = Some(header);
        if self.rooms_board.is_open {
            cx.notify();
        }
    }

    pub(crate) fn walk_rooms_board(&mut self, to: &Shelved, cx: &mut Context<Self>) {
        self.rooms_board.walked_to = Some(to.id().to_owned());
        cx.notify();
    }

    /// The room the board's arrows are on: where they went, else the open one.
    pub(crate) fn rooms_board_at(&self, shelves: &Shelves) -> usize {
        let open = self.room_id();
        let walked_to = self.rooms_board.walked_to.as_deref();
        let on = walked_to.unwrap_or(&open);
        let at = shelves.rooms().position(|room| room.id() == on);
        at.unwrap_or(0)
    }

    pub(crate) fn board(&self, open: String) -> Board {
        let every = self.shelves();
        let first = (self.channels_spoken.times()).map(|_| Rc::new(self.first_of(&every, &open)));
        let unread = every.rooms().filter(|room| self.unread(&room.info));
        Board {
            unread: unread.cloned().collect(),
            first,
            open,
            every: Rc::new(every),
        }
    }

    /// The rooms last spoken in, the open one and those with new messages before any other.
    fn first_of(&self, every: &Shelves, open: &str) -> Shelves {
        let last_spoken = |room: &Shelved| {
            let spoken = match room.peer {
                Some(_) => self.spoken.ready(),
                None => self.channels_spoken.times(),
            };
            crate::rooms::last_spoken(&room.info, spoken)
        };
        let stands = |room: &Shelved| (room.id() == open) | self.unread(&room.info);
        let standing = every.rooms().filter(|room| stands(room)).count();
        let mut rooms: Vec<&Shelved> = every.rooms().collect();
        rooms.sort_by_cached_key(|room| Reverse((stands(room), last_spoken(room))));
        let first = rooms.into_iter().take(FIRST_ROOMS.max(standing));
        every.only(&first.map(Shelved::id).collect())
    }

    /// The reader's list on shelves, each folder's own folders right after it.
    fn shelves(&self) -> Shelves {
        let shelved = |info: &ChannelInfo, peer: Option<Principal>| Shelved {
            info: Rc::new(info.clone()),
            peer,
        };
        let list = self.room_list();
        let (mut filed, mut unfiled) = (Vec::new(), Vec::new());
        for group in self.groups(&list.channels) {
            match group {
                Group::Room(info) => unfiled.push(shelved(info, None)),
                Group::Folder(_, rooms) => {
                    let held = rooms.first();
                    let within = held.map(|info| self.folders_over(&info.channel.id));
                    let (places, names): (Vec<_>, Vec<_>) =
                        within.unwrap_or_default().into_iter().unzip();
                    let shelf = Shelf {
                        name: ShelfName::Folders(names.join(" / ")),
                        rooms: rooms.into_iter().map(|info| shelved(info, None)).collect(),
                    };
                    filed.push((places, shelf));
                }
            }
        }
        filed.sort_by(|(one, _), (other, _)| one.cmp(other));
        let mut shelves: Vec<Shelf> = filed.into_iter().map(|(_, shelf)| shelf).collect();
        let beside_folders = match shelves.is_empty() {
            true => words::CHANNELS,
            false => words::NOT_IN_A_FOLDER,
        };
        let directs = list
            .dms
            .into_iter()
            .map(|dm| shelved(dm.info, Some(dm.peer)));
        for (name, rooms) in [
            (beside_folders, unfiled),
            (words::DIRECT_MESSAGES, directs.collect()),
        ] {
            let name = ShelfName::Own(name);
            shelves.extend((!rooms.is_empty()).then_some(Shelf { name, rooms }));
        }
        Shelves(shelves)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stood(rooms: &[usize], most: usize) -> Vec<Vec<(usize, usize)>> {
        let columns = columns(rooms, most).into_iter();
        let stretches = |column: Column| {
            let stretches = column.into_iter();
            stretches
                .map(|part| (part.shelf, part.rooms.len()))
                .collect()
        };
        columns.map(stretches).collect()
    }

    #[test]
    fn a_shelf_stands_whole_and_the_columns_are_as_even_as_that_leaves_them() {
        let folders = [5, 8, 1, 5, 4, 3, 13, 1, 7, 5];
        assert_eq!(
            stood(&folders, 5),
            [
                vec![(0, 5)],
                vec![(1, 8), (2, 1)],
                vec![(3, 5), (4, 4), (5, 3)],
                vec![(6, 13), (7, 1)],
                vec![(8, 7), (9, 5)],
            ]
        );
    }

    #[test]
    fn a_few_rooms_stand_in_few_columns_and_the_first_shelf_under_the_inbox() {
        let stood = stood(&[2, 1, 1, 1], 5);
        assert_eq!(stood, [vec![(0, 2)], vec![(1, 1), (2, 1)], vec![(3, 1)]]);
    }

    #[test]
    fn a_shelf_that_holds_most_rooms_goes_on_in_the_next_column() {
        let columns = stood(&[40, 5], 4);
        assert_eq!(columns.len(), 4);
        let rooms = |shelf: usize| {
            let parts = columns.iter().flatten().filter(move |part| part.0 == shelf);
            parts.map(|part| part.1).sum::<usize>()
        };
        assert_eq!((rooms(0), rooms(1)), (40, 5));
        let tallest = columns
            .iter()
            .map(|column| column.iter().map(|part| part.1).sum());
        assert!(tallest.max() < Some(15usize), "{columns:?}");
    }

    #[test]
    fn every_room_stands_once_in_no_more_columns_than_fit() {
        for most in 1..8 {
            for shelves in [vec![], vec![1], vec![3, 90, 2], vec![1; 30], vec![200]] {
                let columns = columns(&shelves, most);
                assert!(columns.len() <= most, "{shelves:?} in {most}");
                let stretches = columns.iter().flatten();
                let stood =
                    stretches.flat_map(|part| part.rooms.clone().map(|at| (part.shelf, at)));
                let rooms = shelves.iter().enumerate();
                let rooms = rooms.flat_map(|(shelf, rooms)| (0..*rooms).map(move |at| (shelf, at)));
                assert!(stood.eq(rooms), "{shelves:?} in {most}");
            }
        }
    }

    #[test]
    fn the_arrows_go_across_to_the_room_beside_or_the_last_of_a_shorter_column() {
        let columns = columns(&[5, 8, 1, 5, 4, 3, 13, 1, 7, 5], 5);
        assert_eq!(
            across(&columns, 2, 1),
            7,
            "third of the first to third of the second"
        );
        assert_eq!(across(&columns, 7, -1), 2);
        assert_eq!(across(&columns, 13, -1), 4, "past the end of the first");
        assert_eq!(across(&columns, 2, -1), 2, "nothing before the first");
    }
}
