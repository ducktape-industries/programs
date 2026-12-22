//! Workspace placement of the listed rooms: their direct parents, the top rooms' positions
//! among their siblings and the folders that hold listed rooms.
use std::collections::{BTreeMap, BTreeSet};

use hierarchy::{Folder, Hierarchy, Parent, Placed, ask};
use view::prelude::*;

use crate::Chat;

pub(crate) type Placings = BTreeMap<String, Option<Parent>>;
pub(crate) type Positions = BTreeMap<String, Vec<u8>>;

#[derive(Default)]
pub(crate) struct Grouped {
    filed: BTreeMap<String, u64>,
    names: BTreeMap<u64, String>,
}

pub(crate) enum Place<'a> {
    Top(&'a [u8]),
    Folder(u64),
}

fn top_level(after: Option<Vec<u8>>) -> ask::Level {
    ask::Level {
        parent: Parent::Top,
        page: hierarchy::PageRequest { after, limit: None },
    }
}

async fn positions(host: Host, mut wanted: BTreeSet<String>) -> Result<Positions, Error> {
    let mut positions = Positions::new();
    let mut after = None;
    while !wanted.is_empty() {
        let page = host.query(top_level(after)).await?;
        for row in page.items {
            let Placed::Entry(entry) = row else { continue };
            if wanted.remove(&entry.address) {
                positions.insert(entry.address, entry.position);
            }
        }
        let Some(next) = page.next else { break };
        after = Some(next);
    }
    Ok(positions)
}

/// The address the workspace files a room under.
pub(crate) fn address(room: &str) -> Option<String> {
    ducklink::path(chat::PROGRAM, &[room])
}

/// A new room's name as typed: the folders before its last `/`, which file it once as it is made,
/// and the name after them.
pub(crate) fn folders_named(typed: &str) -> (Vec<String>, String) {
    let mut parts: Vec<String> = typed
        .split('/')
        .map(|part| part.trim().to_owned())
        .collect();
    let name = parts.pop().unwrap_or_default();
    parts.retain(|part| !part.is_empty());
    (parts, name)
}

impl Chat {
    pub(crate) fn placement(&self, room: &str) -> Option<Place<'_>> {
        let address = address(room)?;
        match self.filed.ready()?.get(&address)?.as_ref()? {
            Parent::Top => Some(Place::Top(self.top_positions.ready()?.get(&address)?)),
            Parent::Folder(folder) => Some(Place::Folder(*folder)),
            Parent::Entry(_) => None,
        }
    }

    pub(crate) fn folder_of(&self, room: &str) -> Option<u64> {
        match self.placement(room)? {
            Place::Folder(folder) => Some(folder),
            Place::Top(_) => None,
        }
    }

    /// A folder the list draws, once it is read.
    pub(crate) fn folder(&self, folder: u64) -> Option<&Folder> {
        self.folders.get(&folder)?.ready()?.as_ref()
    }

    fn filed_ask(&self) -> Option<hierarchy::ask::Where> {
        let addresses: Vec<String> = (self.room_list().channels.iter())
            .filter_map(|info| address(&info.channel.id))
            .collect();
        (!addresses.is_empty()).then_some(hierarchy::ask::Where { addresses })
    }

    /// The room just made is filed once where the folders its name was typed under say.
    pub(crate) fn file_made(&mut self, room: &str, folders: Vec<String>, cx: &mut Context<Self>) {
        let Some(address) = address(room).filter(|_| !folders.is_empty()) else {
            return;
        };
        let host = cx.host();
        let op = hierarchy::Op::FileByPath { address, folders };
        let filed = async move { host.ask::<Submit<hierarchy::Hierarchy>>(op).await };
        cx.land(filed, |_, filed, cx| {
            if let Some(problem) = design::failure(&filed) {
                cx.host().log(format!("filing the new room: {problem}"));
            }
        })
        .detach();
    }

    /// The list's rooms moved: where the workspace files them is asked, standing.
    pub(crate) fn settle_filed(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.filed_ask() else {
            self.filed = Live::default();
            self.top_positions = Reread::default();
            self.folders.clear();
            self.group(Default::default(), cx);
            return;
        };
        cx.live_then(
            self,
            |chat| &mut chat.filed,
            ask,
            |rows| Some(rows.into_iter().collect()),
            |chat, cx| chat.read_filed(cx),
            |chat, cx| chat.settle_folders(cx),
        );
    }

    fn read_filed(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.filed_ask() else {
            return;
        };
        cx.reread_then(
            self,
            |chat| &mut *chat.filed,
            move |_, cx| {
                let host = cx.host().clone();
                async move { host.query(ask).await.map(Placings::from_iter) }
            },
            |chat, cx| chat.read_filed(cx),
            |chat, cx| chat.settle_folders(cx),
        );
    }

    pub(crate) fn workspace_changed(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        let touches = |read: &dyn program::Reads| {
            change.is_none_or(|change| change.touches::<Hierarchy, _>(read))
        };
        if !touches(&top_level(None)) {
            return;
        }
        if self.filed.stands() {
            self.read_top(cx);
        } else {
            self.read_filed(cx);
        }
        let moved: Vec<_> = self
            .folders
            .iter()
            .filter(|(id, slot)| !slot.stands() && touches(&ask::Folder { folder: **id }))
            .map(|(id, _)| *id)
            .collect();
        for folder in moved {
            self.read_folder(folder, cx);
        }
    }

    fn read_top(&mut self, cx: &mut Context<Self>) {
        let wanted: BTreeSet<_> = self
            .filed
            .ready()
            .into_iter()
            .flatten()
            .filter(|(_, parent)| matches!(parent, Some(Parent::Top)))
            .map(|(address, _)| address.clone())
            .collect();
        if wanted.is_empty() {
            self.top_positions = Reread::default();
            return;
        }
        cx.reread(
            self,
            |chat| &mut chat.top_positions,
            move |_, cx| positions(cx.host(), wanted),
            Self::read_top,
        );
    }

    // Each folder a room sits in is read, standing; one that holds no listed room any more is let go.
    fn settle_folders(&mut self, cx: &mut Context<Self>) {
        self.read_top(cx);
        let filed: BTreeMap<String, u64> = (self.filed.ready().into_iter().flatten())
            .filter_map(|(address, parent)| match parent {
                Some(Parent::Folder(folder)) => Some((address.clone(), *folder)),
                _ => None,
            })
            .collect();
        let held: BTreeSet<u64> = filed.values().copied().collect();
        self.group(filed, cx);
        self.folders.retain(|folder, _| held.contains(folder));
        for folder in held {
            cx.live_then(
                self,
                move |chat| chat.folders.entry(folder).or_default(),
                hierarchy::ask::Folder { folder },
                Some,
                move |chat, cx| chat.read_folder(folder, cx),
                move |chat, cx| chat.name_folder(folder, cx),
            );
        }
    }

    fn group(&mut self, filed: BTreeMap<String, u64>, cx: &mut Context<Self>) {
        if self.grouped.filed == filed {
            return;
        }
        let held: BTreeSet<u64> = filed.values().copied().collect();
        self.grouped.names.retain(|folder, _| held.contains(folder));
        self.grouped.filed = filed;
        self.rooms_moved(cx);
    }

    fn name_folder(&mut self, folder: u64, cx: &mut Context<Self>) {
        let name = self.folder(folder).map(|folder| folder.name.clone());
        if self.grouped.names.get(&folder) == name.as_ref() {
            return;
        }
        match name {
            Some(name) => self.grouped.names.insert(folder, name),
            None => self.grouped.names.remove(&folder),
        };
        self.rooms_moved(cx);
    }

    fn read_folder(&mut self, folder: u64, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            move |chat| &mut **chat.folders.entry(folder).or_default(),
            move |_, cx| {
                let host = cx.host().clone();
                async move { host.query(hierarchy::ask::Folder { folder }).await }
            },
            move |chat, cx| chat.read_folder(folder, cx),
            move |chat, cx| chat.name_folder(folder, cx),
        );
    }
}
