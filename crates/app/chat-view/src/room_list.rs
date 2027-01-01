//! Both room lists project the visible channels onto the folder tree's mixed top level. A folder
//! groups its direct rooms by name. Other channels keep chat's order and DMs come last. What the
//! screen draws of it is laid out in `laid.rs`.
use std::collections::BTreeMap;

use crate::ChannelInfo;
use chat_contract::Principal;
use identity_role::Known;
use view::accounts::Found;
use view::prelude::*;

use crate::Chat;
use crate::filed::{Folder, Placed};
use crate::laid::Rows;
pub(crate) use crate::rooms::RoomList;
use crate::rooms::held;

// A row of the desktop's list the arrows stand on: a room, or a workspace folder.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Spot {
    Room(String),
    Folder(u64),
}

// A channel no folder holds, or a folder with its channels.
pub(crate) enum Group<'a, 'f> {
    Room(&'a ChannelInfo),
    Folder(Folder<'f>, Vec<&'a ChannelInfo>),
}

// A line of the channel list: a channel, or a folder's row.
pub(crate) enum Line<'a> {
    Room { info: &'a ChannelInfo, depth: usize },
    Folder(FolderLine),
}

// A folder's row: the workspace folder, its name, and while it is closed how many rooms inside are
// unread.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FolderLine {
    pub id: u64,
    pub name: String,
    pub open: bool,
    pub unread: usize,
}

pub(crate) struct DmChoice {
    pub peer: Principal,
    pub name: String,
    pub agent: bool,
}

impl Chat {
    pub(crate) fn room_list(&self) -> RoomList<'_> {
        let mut list = self.held_rooms();
        list.newest_first(self.spoken.ready());
        list
    }

    fn listed_for_me(&self, info: &ChannelInfo) -> bool {
        let sits_out = self.holds_account() & !info.seated;
        !sits_out || self.unread(info)
    }

    pub(crate) fn listed_channels(&self) -> Vec<String> {
        let channels = self.held_rooms().channels.into_iter();
        channels.map(|info| info.channel.id.clone()).collect()
    }

    /// `channels` in the folder tree's order: each room it files in no folder by itself, and each folder with
    /// its rooms by name.
    pub(crate) fn groups<'a>(&self, channels: &[&'a ChannelInfo]) -> Vec<Group<'a, '_>> {
        let mut filed = BTreeMap::new();
        let mut placed = Vec::new();
        let mut loose = Vec::new();
        for &info in channels {
            match self.placement(&info.channel.id) {
                Some(Placed::Top(position)) => placed.push(((false, position), Group::Room(info))),
                Some(Placed::Folder(folder)) => {
                    let new = || (folder, Vec::new());
                    let (_, rooms) = filed.entry(folder.id).or_insert_with(new);
                    rooms.push(info);
                }
                None => loose.push(info),
            }
        }
        for (folder, mut rooms) in filed.into_values() {
            rooms.sort_by_cached_key(|info| info.channel.name.to_lowercase());
            let key = (folder.is_inner, folder.position);
            placed.push((key, Group::Folder(folder, rooms)));
        }
        placed.sort_by_key(|(key, _)| *key);
        let placed = placed.into_iter().map(|(_, group)| group);
        placed.chain(loose.into_iter().map(Group::Room)).collect()
    }

    pub(crate) fn lines<'a>(&self, channels: &[&'a ChannelInfo]) -> Vec<Line<'a>> {
        let mut lines = Vec::new();
        for group in self.groups(channels) {
            match group {
                Group::Room(info) => lines.push(Line::Room { info, depth: 0 }),
                Group::Folder(folder, rooms) => {
                    let open = !self.folded.contains(&folder.id);
                    let unread = match open {
                        true => 0,
                        false => rooms.iter().filter(|info| self.unread(info)).count(),
                    };
                    lines.push(Line::Folder(FolderLine {
                        id: folder.id,
                        name: folder.name.to_owned(),
                        open,
                        unread,
                    }));
                    if open {
                        lines.extend(rooms.into_iter().map(|info| Line::Room { info, depth: 1 }));
                    }
                }
            }
        }
        lines
    }

    // The folder `folder` opened or closed, and kept so for the account's devices.
    pub(crate) fn fold(&mut self, folder: u64, open: bool, cx: &mut Context<Self>) {
        let moved = match open {
            true => self.folded.remove(&folder),
            false => self.folded.insert(folder),
        };
        if moved {
            self.order_moved(cx);
            self.save_folder(folder, cx);
        }
    }

    pub(crate) fn toggle_folder(&mut self, folder: u64, cx: &mut Context<Self>) {
        let open = self.folded.contains(&folder);
        self.fold(folder, open, cx);
    }

    // A press on the row at `spot`: its room opens, or a folder opens or closes.
    pub(crate) fn press_spot(&mut self, spot: &Spot, cx: &mut Context<Self>) {
        match spot {
            Spot::Folder(folder) => self.toggle_folder(*folder, cx),
            Spot::Room(room) => self.choose(room.clone(), cx),
        }
    }

    fn held_rooms(&self) -> RoomList<'_> {
        let channels = self.channels.ready().into_iter().flatten();
        held(
            channels,
            |info| self.listed_for_me(info),
            self.my_account(),
            self.names(),
        )
    }

    pub(crate) fn note_list_drawn(&self) {
        if !self.is_list_drawn {
            (self.list_sought).note(|sought| !std::mem::replace(sought, true));
        }
    }

    pub(crate) fn follow_list_drawn(&mut self, cx: &mut Context<Self>) {
        cx.heed(&self.list_sought, |chat, _, cx| {
            chat.is_list_drawn = true;
            cx.notify();
        })
        .detach();
    }

    /// Whether the home list is on screen.
    pub(crate) fn shows_the_list(&self) -> bool {
        self.is_list_drawn && self.room.is_none() && !self.inbox_open
    }

    pub(crate) fn ask_when_spoken(&mut self, cx: &mut Context<Self>) {
        let channels = self.channels.ready().into_iter().flatten();
        let asked = self
            .my_account()
            .and_then(|mine| crate::rooms::spoken_ask(mine, channels));
        let Some(asked) = asked else {
            self.spoken = Reread::default();
            return;
        };
        cx.stand(
            self,
            |chat| &mut chat.spoken,
            asked,
            crate::queries::spoken_by_room,
            |chat, cx| {
                chat.order_moved(cx);
                if let Some(refusal) = chat.spoken.failed().or(chat.spoken.refused()) {
                    cx.log_refused("when each direct room was last spoken in", refusal);
                }
            },
        );
    }

    fn sought(&self) -> Option<String> {
        if let Some(pick) = &self.dm_pick {
            return Some(pick.query.text().trim().to_owned());
        }
        if let Some(create) = &self.create {
            let text = create.invite_query.text().trim().to_owned();
            return Some(text).filter(|text| !text.is_empty());
        }
        self.details.as_ref()?.adding()
    }

    pub(crate) fn look_for_people(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self.sought() else {
            self.people.close();
            return;
        };
        self.people.only_who_answer(self.dm_pick.is_some());
        Found::look(
            self,
            &text,
            cx,
            |chat| &mut chat.people,
            |chat| &mut chat.accounts,
        );
        let mine = self.my_account();
        let found = self.people.faces();
        let listed = found
            .iter()
            .filter(|face| Some(face.number) != mine)
            .count();
        let full = found.len() >= Found::PER_PAGE as usize || self.people.goes_on();
        let Some(pick) = &mut self.dm_pick else {
            return;
        };
        pick.most = pick.most.max(listed);
        pick.needs_page |= full;
        let is_out = self.people.is_out(&text);
        let entered = (pick.entered).take_if(|entered| !is_out | (*entered != text));
        if entered == Some(text) {
            self.open_first_dm(cx);
        }
    }

    pub(crate) fn show_more_people(&mut self, cx: &mut Context<Self>) {
        Found::show_more(self, cx, |chat| &mut chat.people, |chat| &mut chat.accounts);
    }

    pub(crate) fn dm_choices(&self, query: &str) -> Vec<DmChoice> {
        self.choices_of(self.people.finds(query, self.names()))
    }

    /// Whom New message lists: those `query` finds, and until it is known whether it finds anyone,
    /// those listed before it was typed. None before anyone was ever read.
    pub(crate) fn dm_listed(&self, query: &str) -> Option<Vec<DmChoice>> {
        let found = self.dm_choices(query);
        let is_known = !found.is_empty() | !self.people.is_loading();
        match is_known {
            true => Some(found),
            false => Some(self.choices_of(self.people.before()?)),
        }
    }

    fn choices_of<'a>(&self, found: impl IntoIterator<Item = &'a Known>) -> Vec<DmChoice> {
        let Some(mine) = self.my_account() else {
            return Vec::new();
        };
        let names = self.names();
        let others = found
            .into_iter()
            .filter(|known| chat_contract::offers_dm(mine, known));
        let choice = |peer: Principal| DmChoice {
            name: names.spoken(&peer),
            agent: crate::names::agent(names, &peer),
            peer,
        };
        others
            .map(|known| choice(Principal::Account(known.number)))
            .collect()
    }

    pub(crate) fn begin_dm(&mut self) {
        self.dm_pick.get_or_insert_default();
    }

    pub(crate) fn open_dm(&mut self, peer: Principal, cx: &mut Context<Self>) {
        let (Some(mine), Some(face)) = (self.my_account(), self.names().face(&peer)) else {
            return;
        };
        if !chat_contract::offers_dm(mine, face) {
            return;
        }
        let room = chat_contract::direct_room(mine, face);
        self.dm_pick = None;
        self.choose(room, cx);
    }

    pub(crate) fn open_first_dm(&mut self, cx: &mut Context<Self>) {
        let Some(pick) = &mut self.dm_pick else {
            return;
        };
        let text = pick.query.text().trim().to_owned();
        if !self.people.is_of(&text) {
            pick.entered = self.people.is_out(&text).then_some(text);
            return;
        }
        pick.entered = None;
        if let Some(first) = self.dm_choices(&text).into_iter().next() {
            self.open_dm(first.peer, cx);
        }
    }

    /// The row the room list's arrows are on: where they were left, else the first.
    pub(crate) fn rooms_at(&self, list: &Rows) -> usize {
        let at = |room: &str| list.rows.iter().position(|row| row.room() == Some(room));
        let row = self.rooms_cursor.as_ref().and_then(|spot| match spot {
            Spot::Folder(folder) => folder_at(list, *folder),
            // a room a closed folder hides hands its row to that folder
            Spot::Room(id) => at(id)
                .or_else(|| folder_at(list, self.folder_of(id)?.id))
                .or_else(|| self.in_place_of(id, &at)),
        });
        row.unwrap_or(0)
    }

    pub(crate) fn walk_to(&mut self, list: &Rows, row: usize) {
        if let Some(walked) = list.rows.get(row) {
            self.rooms_cursor = Some(walked.spot());
            self.laid.lines.scroll_to_reveal_item(list.line_of(row));
        }
    }

    // A room the list leaves out (an archived channel) hands its row to the
    // next listed channel after it in the program's order, else to the last
    // one before it.
    fn in_place_of(&self, id: &str, at: &impl Fn(&str) -> Option<usize>) -> Option<usize> {
        if chat_contract::is_direct(id) {
            return None;
        }
        let channels: Vec<&str> = self
            .channels
            .ready()?
            .iter()
            .map(|info| info.channel.id.as_str())
            .filter(|room| !chat_contract::is_direct(room))
            .collect();
        let place = channels.partition_point(|room| *room < id);
        let (before, after) = channels.split_at(place);
        let next = after.iter().copied().find_map(at);
        let last = || before.iter().rev().copied().find_map(at);
        next.or_else(last)
    }
}

fn folder_at(list: &Rows, folder: u64) -> Option<usize> {
    (list.rows.iter()).position(|row| row.folder() == Some(folder))
}
