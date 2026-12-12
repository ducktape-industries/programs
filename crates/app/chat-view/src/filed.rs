//! Where the workspace files each room the list holds, and each folder holding one: the list draws
//! a room under the folder it sits in directly, and every other room below the folders.
use std::collections::BTreeSet;

use hierarchy::{Folder, Parent};
use view::prelude::*;

use crate::Chat;

pub(crate) type Placings = Vec<(String, Option<Parent>)>;

/// The address the workspace files a room under.
pub(crate) fn address(room: &str) -> Option<String> {
    ducklink::path("chat", &[room])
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
    /// The folder the workspace files `room` in directly, once that is read.
    pub(crate) fn folder_of(&self, room: &str) -> Option<u64> {
        let address = address(room)?;
        let placings = self.filed.ready()?;
        let (_, parent) = placings.iter().find(|(filed, _)| *filed == address)?;
        match parent {
            Some(Parent::Folder(folder)) => Some(*folder),
            _ => None,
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
            self.folders.clear();
            return;
        };
        cx.live_then(
            self,
            |chat| &mut chat.filed,
            ask,
            Some,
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
                async move { host.query(ask).await }
            },
            |chat, cx| chat.read_filed(cx),
            |chat, cx| chat.settle_folders(cx),
        );
    }

    // Each folder a room sits in is read, standing; one that holds no listed room any more is let go.
    fn settle_folders(&mut self, cx: &mut Context<Self>) {
        let held: BTreeSet<u64> = (self.filed.ready().into_iter().flatten())
            .filter_map(|(_, parent)| match parent {
                Some(Parent::Folder(folder)) => Some(*folder),
                _ => None,
            })
            .collect();
        self.folders.retain(|folder, _| held.contains(folder));
        for folder in held {
            cx.live_then(
                self,
                move |chat| chat.folders.entry(folder).or_default(),
                hierarchy::ask::Folder { folder },
                Some,
                move |chat, cx| chat.read_folder(folder, cx),
                |chat, cx| chat.rooms_moved(cx),
            );
        }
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
            |chat, cx| chat.rooms_moved(cx),
        );
    }
}
