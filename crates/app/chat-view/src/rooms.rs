//! What chat's room list holds for a reader, the view's and the notifier's alike: each channel its
//! room's rules list for the reader, in the program's order, then their direct rooms by their newest
//! message. Which folder a room sits in is the workspace's (`filed.rs`).
use std::cmp::Reverse;
use std::collections::BTreeMap;

use chat_contract::{PageRequest, Principal};
use conversations_contract::view::Names;
use view::Task;
use view::prelude::{Error, Host};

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

// When each of a reader's direct rooms last spoke: its newest message's time, read once per head.
#[derive(Default)]
pub(crate) struct DmHeads(BTreeMap<String, DmHead>);

#[derive(Default)]
struct DmHead {
    seq: u64,
    time: Option<u64>,
    reading: Option<Task<()>>,
}

impl DmHeads {
    // The direct rooms of `mine` among `rooms` whose head moved since it was read, with that head;
    // a room no longer there is forgotten.
    pub fn moved<'a>(
        &mut self,
        mine: u64,
        rooms: impl IntoIterator<Item = &'a ChannelInfo>,
    ) -> Vec<(String, u64)> {
        let heads: BTreeMap<&str, u64> = (rooms.into_iter())
            .filter(|info| direct_of_mine(mine, &info.channel.id))
            .map(|info| (info.channel.id.as_str(), info.head_seq.unwrap_or_default()))
            .collect();
        self.0.retain(|id, _| heads.contains_key(id.as_str()));
        let mut moved = Vec::new();
        for (id, seq) in heads {
            let head = self.0.entry(id.to_owned()).or_default();
            if seq > 0 && head.seq != seq {
                head.seq = seq;
                moved.push((id.to_owned(), seq));
            }
        }
        moved
    }

    pub fn reading(&mut self, id: &str, seq: u64, task: Task<()>) {
        if let Some(head) = self.0.get_mut(id).filter(|head| head.seq == seq) {
            head.reading = Some(task);
        }
    }

    // The time read for `id` at `seq`: kept while `seq` is still its head; true when it moved.
    pub fn landed(&mut self, id: &str, seq: u64, time: Option<u64>) -> bool {
        let Some(head) = self.0.get_mut(id).filter(|head| head.seq == seq) else {
            return false;
        };
        head.reading = None;
        let was = head.time;
        head.time = time.or(was);
        head.time != was
    }

    pub fn newest_first(&self, dms: &mut [DmEntry]) {
        dms.sort_by_key(|dm| {
            let created = dm.info.channel.created_at;
            let head = self.0.get(&dm.info.channel.id);
            Reverse(head.and_then(|head| head.time).unwrap_or(created))
        });
    }
}

// The time of `channel_id`'s message `seq`, as `viewer` reads it.
pub(crate) async fn newest(
    host: Host,
    channel_id: String,
    seq: u64,
    viewer: Vec<Principal>,
) -> Result<Option<u64>, Error> {
    let rows = host
        .query(conversations_contract::ask::MessagesAroundAt {
            at: crate::place::address(&channel_id),
            seq,
            viewer,
            page: PageRequest {
                after: None,
                limit: Some(1),
            },
        })
        .await?;
    Ok(rows
        .into_iter()
        .find(|row| row.seq == seq)
        .map(|row| row.time))
}
