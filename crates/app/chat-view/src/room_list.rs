//! Both room lists project the visible channels onto Workspace's mixed top level. A folder
//! groups its direct rooms by name. Other channels keep chat's order and DMs come last.
use std::collections::{BTreeMap, HashMap};

use crate::ChannelInfo;
use chat_contract::Principal;
use view::accounts::Found;
use view::prelude::*;

use crate::Chat;
use crate::filed::Place;
use crate::rooms::held;
pub(crate) use crate::rooms::{DmEntry, RoomList};

// A row of the desktop's list the arrows stand on: a room, or a workspace folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    Room(String),
    Folder(u64),
}

impl Spot {
    // the room the row opens: none for a folder
    pub(crate) fn room(&self) -> Option<&str> {
        match self {
            Spot::Room(room) => Some(room),
            Spot::Folder(_) => None,
        }
    }
}

// A line of the channel list as drawn: a channel, or a folder's row.
pub(crate) enum Line<'a> {
    Room { info: &'a ChannelInfo, depth: usize },
    Folder(FolderLine),
}

impl Line<'_> {
    pub(crate) fn spot(&self) -> Spot {
        match self {
            Line::Room { info, .. } => Spot::Room(info.channel.id.clone()),
            Line::Folder(folder) => Spot::Folder(folder.id),
        }
    }
}

// A folder's row: the workspace folder, its name, and while it is closed how many rooms inside are
// unread.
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
    pub(crate) fn rooms_came(
        &self,
        lines: &[Line],
        dms: &[DmEntry],
        cx: &App,
    ) -> HashMap<String, usize> {
        let rooms = lines.iter().filter_map(|line| match line {
            Line::Room { info, .. } => Some(*info),
            Line::Folder(_) => None,
        });
        let rooms = rooms.chain(dms.iter().map(|dm| dm.info));
        self.listed_rooms
            .turns(rooms.map(|info| info.channel.id.clone()), cx)
    }

    pub(crate) fn room_list(&self) -> RoomList<'_> {
        let mut list = self.held_rooms();
        list.newest_first(self.spoken.ready());
        list
    }

    fn listed_for_me(&self, info: &ChannelInfo) -> bool {
        let unseated = self.seat(&info.channel.id) == Some(false);
        let open = (self.room.as_ref()).is_some_and(|room| room.id == info.channel.id);
        !unseated || open || self.unread(info)
    }

    pub(crate) fn lines<'a>(&self, channels: &[&'a ChannelInfo]) -> Vec<Line<'a>> {
        enum Group<'a, 'f> {
            Room(&'a ChannelInfo),
            Folder(&'f hierarchy_contract::Folder, Vec<&'a ChannelInfo>),
        }
        let mut filed = BTreeMap::new();
        let mut placed = Vec::new();
        let mut loose = Vec::new();
        for &info in channels {
            match self.placement(&info.channel.id) {
                Some(Place::Top(position)) => placed.push(((false, position), Group::Room(info))),
                Some(Place::Folder(id)) => match self.folder(id) {
                    Some(folder) => {
                        let (_, rooms) = filed.entry(id).or_insert_with(|| (folder, Vec::new()));
                        rooms.push(info);
                    }
                    None => loose.push(info),
                },
                None => loose.push(info),
            }
        }
        for (folder, rooms) in filed.into_values() {
            let key = (folder.parent.is_some(), folder.position.as_slice());
            placed.push((key, Group::Folder(folder, rooms)));
        }
        placed.sort_by_key(|(key, _)| *key);
        let mut lines = Vec::new();
        for (_, group) in placed {
            match group {
                Group::Room(info) => lines.push(Line::Room { info, depth: 0 }),
                Group::Folder(folder, mut rooms) => {
                    let open = !self.folded.contains(&folder.id);
                    let unread = match open {
                        true => 0,
                        false => rooms.iter().filter(|info| self.unread(info)).count(),
                    };
                    lines.push(Line::Folder(FolderLine {
                        id: folder.id,
                        name: folder.name.clone(),
                        open,
                        unread,
                    }));
                    if open {
                        rooms.sort_by_cached_key(|info| info.channel.name.to_lowercase());
                        lines.extend(rooms.into_iter().map(|info| Line::Room { info, depth: 1 }));
                    }
                }
            }
        }
        lines.extend(loose.into_iter().map(|info| Line::Room { info, depth: 0 }));
        lines
    }

    // The folder `folder` opened or closed, and kept so for the account's devices.
    pub(crate) fn fold(&mut self, folder: u64, open: bool, cx: &mut Context<Self>) {
        let moved = match open {
            true => self.folded.remove(&folder),
            false => self.folded.insert(folder),
        };
        if moved {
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

    pub(crate) fn settle_spoken(&mut self, cx: &mut Context<Self>) {
        let (Some(mine), Some(channels)) = (self.my_account(), self.channels.ready()) else {
            return;
        };
        let Some(asked) = crate::rooms::spoken_ask(mine, channels) else {
            self.spoken = Reread::default();
            return;
        };
        cx.stand(
            self,
            |chat| &mut chat.spoken,
            asked,
            crate::queries::spoken_by_room,
            |chat, cx| {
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
        let details = self.details.as_ref()?;
        let adding = details.sheet == Some(crate::state::DetailsSheet::Add);
        adding.then(|| details.member_draft.text().trim().to_owned())
    }

    pub(crate) fn look_for_people(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self.sought() else {
            self.people.close();
            return;
        };
        Found::look(
            self,
            &text,
            cx,
            |chat| &mut chat.people,
            |chat| &mut chat.accounts,
        );
        let Some(pick) = &mut self.dm_pick else {
            return;
        };
        pick.entered.take_if(|entered| *entered != text);
        let found = pick.entered.is_some() & self.people.is_of(&text);
        if found {
            self.open_first_dm(cx);
        }
    }

    pub(crate) fn show_more_people(&mut self, cx: &mut Context<Self>) {
        Found::show_more(self, cx, |chat| &mut chat.people, |chat| &mut chat.accounts);
    }

    pub(crate) fn dm_choices(&self, query: &str) -> Vec<DmChoice> {
        let Some(mine) = self.my_account() else {
            return Vec::new();
        };
        let names = self.names();
        let found = self.people.finds(query, names).into_iter();
        let others = found.filter(|face| face.number != mine);
        let choice = |peer: Principal| DmChoice {
            name: names.spoken(&peer),
            agent: crate::names::agent(names, &peer),
            peer,
        };
        others
            .map(|face| choice(Principal::Account(face.number)))
            .collect()
    }

    pub(crate) fn begin_dm(&mut self) {
        self.dm_pick.get_or_insert_default();
    }

    pub(crate) fn open_dm(&mut self, peer: Principal, cx: &mut Context<Self>) {
        let (Some(mine), Some(account)) = (self.my_account(), peer.account()) else {
            return;
        };
        let room = chat_contract::direct_channel_id(mine, account, self.names().afar(account));
        self.dm_pick = None;
        self.choose(room, cx);
    }

    pub(crate) fn open_first_dm(&mut self, cx: &mut Context<Self>) {
        let Some(pick) = &mut self.dm_pick else {
            return;
        };
        let text = pick.query.text().trim().to_owned();
        if !self.people.is_of(&text) {
            pick.entered = Some(text);
            return;
        }
        pick.entered = None;
        if let Some(first) = self.dm_choices(&text).into_iter().next() {
            self.open_dm(first.peer, cx);
        }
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
            Spot::Folder(_) => spots.iter().position(|listed| listed == spot),
            // a room a closed folder hides hands its row to that folder
            Spot::Room(id) => at(id)
                .or_else(|| self.folding(id, spots))
                .or_else(|| self.in_place_of(id, &at)),
        };
        row.unwrap_or(0)
    }

    // the row of the folder drawn that files the channel `id`
    fn folding(&self, id: &str, spots: &[Spot]) -> Option<usize> {
        let folder = Spot::Folder(self.folder_of(id)?);
        spots.iter().position(|listed| *listed == folder)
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
