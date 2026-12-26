//! Workspace placement of the listed rooms: the folders each sits within from the top down, the top
//! rooms' positions among their siblings and the folders that hold listed rooms.
use std::collections::{BTreeMap, BTreeSet};

use hierarchy_contract::{Folder, Parent, Placed, Step, ask};
use view::prelude::*;

use crate::Chat;
use crate::laid::is_coming;

/// What each address sits within, from the top down, or nothing for one the workspace files nowhere.
pub(crate) type Placings = BTreeMap<String, Option<Vec<Step>>>;
pub(crate) type Positions = BTreeMap<String, Vec<u8>>;

pub(crate) enum Place<'a> {
    Top(&'a [u8]),
    Folder(u64),
}

fn top_level(after: Option<Vec<u8>>) -> ask::Level {
    ask::Level {
        parent: Parent::Top,
        page: hierarchy_contract::PageRequest { after, limit: None },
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
    ducklink::path(chat_contract::PROGRAM, &[room])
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
        match self.filed.ready()?.get(&address)?.as_ref()?.last() {
            None => Some(Place::Top(self.top_positions.ready()?.get(&address)?)),
            Some(Step::Folder { folder, .. }) => Some(Place::Folder(*folder)),
            Some(Step::Entry(_)) => None,
        }
    }

    /// The folders `room` sits within, from the top down: where each stands among its siblings, and its
    /// name.
    pub(crate) fn folders_over(&self, room: &str) -> Vec<(&[u8], &str)> {
        let steps = address(room).and_then(|address| self.filed.ready()?.get(&address)?.as_ref());
        let folders = steps.into_iter().flatten().filter_map(|step| match step {
            Step::Folder { folder, name } => {
                let read = self.folder(*folder);
                let position = read.map_or(&[][..], |folder| folder.position.as_slice());
                Some((position, name.as_str()))
            }
            Step::Entry(_) => None,
        });
        folders.collect()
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

    /// The room just made is filed once where the folders its name was typed under say.
    pub(crate) fn file_made(&mut self, room: &str, folders: Vec<String>, cx: &mut Context<Self>) {
        let Some(address) = address(room).filter(|_| !folders.is_empty()) else {
            return;
        };
        let host = cx.host();
        let op = hierarchy_contract::Op::FileByPath { address, folders };
        let filed = async move { host.ask::<Submit<hierarchy_contract::Contract>>(op).await };
        cx.land(filed, |chat, filed, cx| {
            if let Some(problem) = design::failure(&filed) {
                chat.notice = crate::words::unfiled(&problem);
                cx.notify();
            }
        })
        .detach();
    }

    pub(crate) fn is_filed(&self) -> bool {
        let comes = is_coming(&self.filed) | is_coming(&self.top_positions);
        let mut folders = self.folders.values();
        !comes & !folders.any(|folder| is_coming(folder))
    }

    /// Where the workspace files the listed channels, asked as they move and standing.
    pub(crate) fn ask_where_filed(&mut self, cx: &mut Context<Self>) {
        let channels = self.listed_channels();
        let addresses: Vec<String> = channels.iter().filter_map(|room| address(room)).collect();
        if addresses.is_empty() {
            self.filed = Reread::default();
            self.top_positions = Reread::default();
            self.folders.clear();
            return;
        }
        cx.stand(
            self,
            |chat| &mut chat.filed,
            ask::Trails { addresses },
            Placings::from_iter,
            |chat, cx| {
                chat.order_moved(cx);
                chat.settle_folders(cx);
            },
        );
    }

    fn read_top(&mut self, cx: &mut Context<Self>) {
        let wanted: BTreeSet<_> = self
            .filed
            .ready()
            .into_iter()
            .flatten()
            .filter(|(_, within)| within.as_ref().is_some_and(Vec::is_empty))
            .map(|(address, _)| address.clone())
            .collect();
        if wanted.is_empty() {
            self.top_positions = Reread::default();
            return;
        }
        cx.reread_then(
            self,
            |chat| &mut chat.top_positions,
            move |_, reading| positions(reading.host(), wanted),
            Self::read_top,
            Self::order_moved,
        );
    }

    // Each folder a room sits within is read, standing; one no listed room sits within any more is let
    // go.
    fn settle_folders(&mut self, cx: &mut Context<Self>) {
        self.read_top(cx);
        let trails = self.filed.ready().into_iter().flatten();
        let steps = trails.filter_map(|(_, within)| within.as_ref()).flatten();
        let folders = steps.filter_map(|step| match step {
            Step::Folder { folder, .. } => Some(*folder),
            Step::Entry(_) => None,
        });
        let held: BTreeSet<u64> = folders.collect();
        self.folders.retain(|folder, _| held.contains(folder));
        for folder in held {
            cx.stand(
                self,
                move |chat| chat.folders.entry(folder).or_default(),
                ask::Folder { folder },
                |folder| folder,
                Self::order_moved,
            );
        }
    }
}
