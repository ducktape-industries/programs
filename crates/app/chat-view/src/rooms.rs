//! What chat's room list holds for a reader, the view's and the notifier's alike: each channel its
//! room's rules list for the reader, under the folders a `/` in a name files, in the reader's order,
//! then their direct rooms by their newest message.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize};
use chat::{PageRequest, Principal};
use conversations::view::Names;
use view::Task;
use view::prelude::{Error, Host};

use crate::ChannelInfo;
use crate::names::{direct_of_mine, direct_peer_of};

#[derive(BorshSerialize, BorshDeserialize, Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Entry {
    Room(String),
    Folder(String),
}

// A direct room in the list: the room and the other person.
pub(crate) struct DmEntry<'a> {
    pub info: &'a ChannelInfo,
    pub peer: Principal,
}

pub(crate) struct RoomList<'a> {
    pub channels: Vec<&'a ChannelInfo>,
    pub dms: Vec<DmEntry<'a>>,
}

// A channel's name in parts: the folder before its first `/` and the name after it, each trimmed,
// later `/`s the name's own. A name with no `/`, or nothing on one side of the first, is one part,
// as it is.
pub(crate) fn segments(name: &str) -> Vec<&str> {
    match name.split_once('/') {
        Some((folder, rest)) if !folder.trim().is_empty() && !rest.trim().is_empty() => {
            vec![folder.trim(), rest.trim()]
        }
        _ => vec![name],
    }
}

#[derive(Default)]
pub(crate) struct Tree<'a> {
    pub(crate) top: Vec<Node<'a>>,
    pub(crate) folders: Vec<Folder<'a>>,
    // each folder's place in `folders`, by its path
    places: BTreeMap<String, usize>,
}

pub(crate) enum Node<'a> {
    Room(&'a ChannelInfo),
    Folder(usize),
}

pub(crate) struct Folder<'a> {
    pub(crate) path: String,
    pub(crate) name: &'a str,
    pub(crate) own: Option<&'a ChannelInfo>,
    pub(crate) nodes: Vec<Node<'a>>,
}

impl<'a> Tree<'a> {
    pub(crate) fn of(channels: &[&'a ChannelInfo]) -> Self {
        let paths: BTreeSet<String> = channels
            .iter()
            .flat_map(|info| {
                let parts = segments(&info.channel.name);
                (1..parts.len()).map(move |end| parts[..end].join("/"))
            })
            .collect();
        let mut tree = Tree::default();
        for &info in channels {
            let parts = segments(&info.channel.name);
            // the first channel named as a folder is the folder's own row
            if paths.contains(&parts.join("/"))
                && let Some(at) = tree.folder(&parts)
                && tree.folders[at].own.is_none()
            {
                tree.folders[at].own = Some(info);
                continue;
            }
            let dirs = parts.split_last().map_or(&[][..], |(_, dirs)| dirs);
            let above = tree.folder(dirs);
            tree.nodes(above).push(Node::Room(info));
        }
        tree
    }

    // The folder at `parts`, made where it is not yet, with each folder
    // above it, after what its parent holds; none for no parts.
    fn folder(&mut self, parts: &[&'a str]) -> Option<usize> {
        let mut above = None;
        for (depth, &name) in parts.iter().enumerate() {
            let path = parts[..=depth].join("/");
            let at = match self.places.get(&path).copied() {
                Some(at) => at,
                None => {
                    let at = self.folders.len();
                    self.places.insert(path.clone(), at);
                    self.folders.push(Folder {
                        path,
                        name,
                        own: None,
                        nodes: Vec::new(),
                    });
                    self.nodes(above).push(Node::Folder(at));
                    at
                }
            };
            above = Some(at);
        }
        above
    }

    // Each level, the top and each folder's, in the reader's `order`: what it leaves out first, in
    // the order it stood, then what it names, in its order.
    pub(crate) fn arrange(&mut self, order: &[Entry]) {
        let top = std::mem::take(&mut self.top);
        self.top = self.ranked(top, order);
        for at in 0..self.folders.len() {
            let nodes = std::mem::take(&mut self.folders[at].nodes);
            self.folders[at].nodes = self.ranked(nodes, order);
        }
    }

    fn ranked(&self, mut nodes: Vec<Node<'a>>, order: &[Entry]) -> Vec<Node<'a>> {
        let rank = |node: &Node| {
            let entry = self.entry(node);
            order.iter().position(|listed| *listed == entry)
        };
        nodes.sort_by_cached_key(|node| rank(node).map_or((false, 0), |at| (true, at)));
        nodes
    }

    pub(crate) fn entry(&self, node: &Node) -> Entry {
        match *node {
            Node::Room(info) => Entry::Room(info.channel.id.clone()),
            Node::Folder(at) => Entry::Folder(self.folders[at].path.clone()),
        }
    }

    fn nodes(&mut self, folder: Option<usize>) -> &mut Vec<Node<'a>> {
        match folder {
            Some(at) => &mut self.folders[at].nodes,
            None => &mut self.top,
        }
    }

    // every channel in `nodes`, each folder's own included
    pub(crate) fn rooms(&self, nodes: &[Node<'a>]) -> Vec<&'a ChannelInfo> {
        let mut rooms = Vec::new();
        for node in nodes {
            match *node {
                Node::Room(info) => rooms.push(info),
                Node::Folder(at) => {
                    let folder = &self.folders[at];
                    rooms.extend(folder.own);
                    rooms.extend(self.rooms(&folder.nodes));
                }
            }
        }
        rooms
    }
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
        let direct = chat::is_direct(id);
        let pond = chat::pond_link(id).is_some();
        let listed = (direct || listed_for_me(info)) && !info.channel.archived && !pond;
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
            .map(|info| (info.channel.id.as_str(), info.head_seq))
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
        .query(conversations::ask::MessagesAround {
            resource: chat::room(&channel_id),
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

pub(crate) fn in_order<'a>(channels: &[&'a ChannelInfo], order: &[Entry]) -> Vec<&'a ChannelInfo> {
    let mut tree = Tree::of(channels);
    tree.arrange(order);
    tree.rooms(&tree.top)
}
