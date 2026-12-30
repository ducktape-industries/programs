//! Workspace placement of the listed rooms: what each sits within from the top down, and where among
//! what sits beside it.
use std::collections::BTreeMap;

use hierarchy_trait::{Child, Place, Sits, Stands, Step, ask};
use view::prelude::*;

use crate::Chat;
use crate::laid::is_coming;

/// Where each address sits, or nothing for one the workspace files nowhere.
pub(crate) type Placings = BTreeMap<String, Option<Sits>>;

pub(crate) enum Placed<'a> {
    Top(&'a [u8]),
    Folder(Folder<'a>),
}

/// A folder that holds a listed room by itself.
#[derive(Clone, Copy)]
pub(crate) struct Folder<'a> {
    pub id: u64,
    pub name: &'a str,
    pub position: &'a [u8],
    /// Whether another folder or a resource holds it.
    pub is_inner: bool,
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
    fn sits(&self, room: &str) -> Option<&Sits> {
        self.filed.ready()?.get(&address(room)?)?.as_ref()
    }

    pub(crate) fn placement(&self, room: &str) -> Option<Placed<'_>> {
        let sits = self.sits(room)?;
        let Some((last, over)) = sits.within.split_last() else {
            return Some(Placed::Top(&sits.position));
        };
        match last {
            Step::Folder {
                folder,
                name,
                position,
            } => Some(Placed::Folder(Folder {
                id: *folder,
                name,
                position,
                is_inner: !over.is_empty(),
            })),
            Step::Resource(_) => None,
        }
    }

    /// The folders `room` sits within, from the top down: where each stands among its siblings, and its
    /// name.
    pub(crate) fn folders_over(&self, room: &str) -> Vec<(&[u8], &str)> {
        let steps = self.sits(room).map(|sits| sits.within.iter());
        let folders = steps.into_iter().flatten().filter_map(|step| match step {
            Step::Folder { name, position, .. } => Some((position.as_slice(), name.as_str())),
            Step::Resource(_) => None,
        });
        folders.collect()
    }

    pub(crate) fn folder_of(&self, room: &str) -> Option<Folder<'_>> {
        match self.placement(room)? {
            Placed::Folder(folder) => Some(folder),
            Placed::Top(_) => None,
        }
    }

    /// The room just made is filed once where the folders its name was typed under say.
    pub(crate) fn file_made(&mut self, room: &str, folders: Vec<String>, cx: &mut Context<Self>) {
        let Some(address) = address(room).filter(|_| !folders.is_empty()) else {
            return;
        };
        let host = cx.host();
        let filing = hierarchy_trait::act::File {
            child: Child::Resource(address),
            place: Place::Folders(folders),
            shown: false,
        };
        let filed = async move { host.send(filing).await };
        cx.land(filed, |chat, filed, cx| {
            if let Some(problem) = design::failure(&filed) {
                chat.notice = crate::words::unfiled(&problem);
                cx.notify();
            }
        })
        .detach();
    }

    pub(crate) fn is_filed(&self) -> bool {
        !is_coming(&self.filed)
    }

    /// Where the workspace files the listed channels, asked as they move and standing.
    pub(crate) fn ask_where_filed(&mut self, cx: &mut Context<Self>) {
        let channels = self.listed_channels();
        let addresses: Vec<String> = channels.iter().filter_map(|room| address(room)).collect();
        if addresses.is_empty() {
            self.filed = Reread::default();
            return;
        }
        let children = addresses.iter().cloned().map(Child::Resource).collect();
        let sit = move |stands: Vec<Stands>| {
            let sits = stands.into_iter().map(Stands::sits);
            addresses.iter().cloned().zip(sits).collect()
        };
        cx.stand(
            self,
            |chat| &mut chat.filed,
            ask::Located { children },
            sit,
            Self::order_moved,
        );
    }
}
