//! What chat's room list holds for a reader, the view's and the notifier's alike: each channel its
//! room's rules list for the reader, in the program's order, then their direct rooms by their newest
//! message. Which folder a room sits in is the workspace's (`filed.rs`).
use std::cmp::Reverse;
use std::collections::BTreeMap;

use chat_contract::Principal;
use messaging_trait::ask::Heads;
use messaging_trait::{PageRequest, Places, Resource};
use view::accounts::Names;

use crate::ChannelInfo;
use crate::names::{direct_of_mine, direct_peer_of};

// A direct room in the list: the room and the other person.
pub(crate) struct DmEntry<'a> {
    pub info: &'a ChannelInfo,
    pub peer: Principal,
}

pub(crate) struct RoomList<'a> {
    pub channels: Vec<&'a ChannelInfo>,
    pub dms: Vec<DmEntry<'a>>,
}

pub(crate) fn held<'a>(
    channels: impl IntoIterator<Item = &'a ChannelInfo>,
    listed_for_me: impl Fn(&ChannelInfo) -> bool,
    mine: Option<u64>,
    names: &Names,
) -> RoomList<'a> {
    let mut list = RoomList {
        channels: Vec::new(),
        dms: Vec::new(),
    };
    for (_, info) in view::keyed(channels, |info| info.channel.id.clone()) {
        let id = info.channel.id.as_str();
        let direct = chat_contract::is_direct(id);
        let listed = (direct || listed_for_me(info)) && !info.channel.archived;
        if !listed {
            continue;
        }
        if !direct {
            list.channels.push(info);
            continue;
        }
        list.dms.extend(
            mine.and_then(|mine| direct_peer_of(names, mine, id))
                .map(|peer| DmEntry { info, peer }),
        );
    }
    list.dms = view::keyed(list.dms, |dm| crate::names::peer_key(&dm.peer))
        .map(|(_, dm)| dm)
        .collect();
    list
}

impl RoomList<'_> {
    pub(crate) fn newest_first(&mut self, spoken: Option<&BTreeMap<String, u64>>) {
        self.dms
            .sort_by_key(|dm| Reverse(last_spoken(dm.info, spoken)));
    }
}

/// When `info`'s room was last spoken in by `spoken`, as it was made where nobody spoke yet.
pub(crate) fn last_spoken(info: &ChannelInfo, spoken: Option<&BTreeMap<String, u64>>) -> u64 {
    let room = &info.channel;
    let said = spoken.and_then(|spoken| spoken.get(&room.id).copied());
    said.unwrap_or(room.created_at)
}

pub(crate) fn spoken_ask<'a>(
    mine: u64,
    rooms: impl IntoIterator<Item = &'a ChannelInfo>,
) -> Option<Heads> {
    let resources: Vec<_> = (rooms.into_iter())
        .filter(|info| direct_of_mine(mine, &info.channel.id))
        .map(|info| crate::place::resource(&info.channel.id))
        .collect();
    (!resources.is_empty()).then(|| spoken_in(resources))
}

/// When each of these places was last spoken in, those where nobody spoke left out.
pub(crate) fn spoken_in(resources: Vec<Resource>) -> Heads {
    Heads {
        of: Places::Spoken(resources),
        page: PageRequest::every(),
    }
}
