//! Chat's answer to `notify.lists`, `notify.folder_lists`, `notify.titles` and `notify.endings`: the
//! account's rooms in folders in its reader's order, then its direct rooms newest first, flat or a
//! level at a time, each asked room's title, and which asked rooms are archived; each as it moves.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chat::Principal;
use view::methods::{
    AnswerEnded, AnswerFolderList, AnswerList, AnswerTitles, EndingAsks, FolderAsks, FolderRow,
    ListAsks, ListRow, TitleAsks, WatchEndingAsks, WatchFolderAsks, WatchListAsks, WatchTitleAsks,
    refusal,
};
use view::prelude::*;
use view::store;

use super::{ChatNotices, log_refused};
use crate::ChannelInfo;
use crate::names::{direct_peer_of, room_title};
use crate::rooms::{DmHeads, Entry, Node, Tree, held, label, newest};
use conversations::view::Names;

// The open asks, and what the session account's list is read from beside the names and rooms.
#[derive(Default)]
pub(super) struct Lists {
    asks: ListAsks,
    folder_asks: FolderAsks,
    title_asks: TitleAsks,
    ending_asks: EndingAsks,
    era: u64,
    seated: Option<BTreeSet<String>>,
    seated_for: Option<Rc<Vec<ChannelInfo>>>,
    seating: bool,
    order: Option<Vec<Entry>>,
    ordering: bool,
    order_again: bool,
    heads: DmHeads,
    failed: BTreeMap<&'static str, String>,
}

impl Lists {
    // The open asks alone, for a reader or a network the rest was read for no longer.
    pub(super) fn kept(self) -> Self {
        Self {
            asks: self.asks,
            folder_asks: self.folder_asks,
            title_asks: self.title_asks,
            ending_asks: self.ending_asks,
            era: self.era + 1,
            ..Self::default()
        }
    }

    fn asked(&self) -> bool {
        !self.asks.is_empty() || !self.folder_asks.is_empty()
    }
}

/// The list read whole: flat for `notify.lists`, and each level of it for `notify.folder_lists`.
#[derive(Default)]
struct Levels {
    flat: Vec<ListRow>,
    top: Vec<FolderRow>,
    folders: BTreeMap<String, Vec<FolderRow>>,
}

impl Levels {
    fn level(&self, folder: Option<&str>) -> Vec<FolderRow> {
        match folder {
            None => self.top.clone(),
            Some(path) => self.folders.get(path).cloned().unwrap_or_default(),
        }
    }
}

impl ChatNotices {
    pub(super) fn follow_list_asks(cx: &mut Context<Self>) {
        cx.follow::<WatchListAsks>((), |notices, asked, cx| match asked {
            Ok(asked) => {
                notices.lists.asks.heard(asked);
                notices.lists_moved(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the list asks", &refused),
        })
        .detach();
        cx.follow::<WatchFolderAsks>((), |notices, asked, cx| match asked {
            Ok(asked) => {
                notices.lists.folder_asks.heard(asked);
                notices.lists_moved(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the folder list asks", &refused),
        })
        .detach();
        cx.follow::<WatchTitleAsks>((), |notices, asked, cx| match asked {
            Ok(asked) => {
                notices.lists.title_asks.heard(asked);
                notices.answer_titles(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the title asks", &refused),
        })
        .detach();
        cx.follow::<WatchEndingAsks>((), |notices, asked, cx| match asked {
            Ok(asked) => {
                notices.lists.ending_asks.heard(asked);
                notices.answer_endings(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the ending asks", &refused),
        })
        .detach();
    }

    pub(super) fn lists_landed(&mut self, what: &'static str, cx: &mut Context<Self>) {
        self.lists.failed.remove(what);
        self.lists_moved(cx);
    }

    pub(super) fn lists_refused(
        &mut self,
        what: &'static str,
        refused: &Error,
        cx: &mut Context<Self>,
    ) {
        (self.lists.failed).insert(what, format!("{what}: {refused}"));
        self.answer_lists(cx);
    }

    pub(super) fn order_moved(&mut self, cx: &mut Context<Self>) {
        match self.lists.asked() {
            true => self.read_order(cx),
            false => self.lists.order = None,
        }
    }

    pub(super) fn lists_moved(&mut self, cx: &mut Context<Self>) {
        self.answer_titles(cx);
        self.answer_endings(cx);
        if !self.lists.asked() {
            return;
        }
        if self.lists.order.is_none() {
            self.read_order(cx);
        }
        self.read_seated(cx);
        self.read_dm_heads(cx);
        self.answer_lists(cx);
    }

    // A read of this era's list: what lands after the seat or network moved is dropped.
    fn load_list<T: 'static>(
        &self,
        work: impl Future<Output = Result<T, Error>> + 'static,
        land: impl FnOnce(&mut Self, Result<T, Error>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let era = self.lists.era;
        let land = move |notices: &mut Self, answer, cx: &mut Context<Self>| {
            if notices.lists.era == era {
                land(notices, answer, cx);
            }
        };
        self.load(work, land, cx);
    }

    fn answer_lists(&mut self, cx: &mut Context<Self>) {
        let Some(levels) = self.levels() else {
            return;
        };
        let lists = &mut self.lists;
        let (answers, folder_answers) = match &levels {
            Ok(levels) => {
                let level = |folder: Option<&str>| levels.level(folder);
                let flat = lists.asks.answers(Ok(levels.flat.as_slice()));
                (flat, lists.folder_asks.answers(Ok(&level)))
            }
            Err(why) => {
                let flat = lists.asks.answers(Err(why.as_str()));
                (flat, lists.folder_asks.answers(Err(why.as_str())))
            }
        };
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerList>(answer);
        }
        for answer in folder_answers {
            host.notify::<AnswerFolderList>(answer);
        }
    }

    fn answer_titles(&mut self, cx: &mut Context<Self>) {
        let (Some(names), Some(rooms)) = (&self.names, &self.rooms) else {
            return;
        };
        let me = self.session.account;
        let title = |item: &str| {
            let room = item.split('/').next().unwrap_or(item);
            let name = (rooms.iter())
                .find(|info| info.channel.id == room)
                .map(|info| info.channel.name.as_str());
            room_title(Some(&**names), me, room, name)
        };
        let answers = self.lists.title_asks.answers(&title);
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerTitles>(answer);
        }
    }

    fn answer_endings(&mut self, cx: &mut Context<Self>) {
        let Some(rooms) = &self.rooms else {
            return;
        };
        let has_ended = |item: &str| {
            let room = item.split('/').next().unwrap_or(item);
            (rooms.iter()).any(|info| (info.channel.id == room) & info.channel.archived)
        };
        let answers = self.lists.ending_asks.answers(&has_ended);
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerEnded>(answer);
        }
    }

    // The list as it stands, or why it cannot be read; none while a part is still to come.
    fn levels(&self) -> Option<Result<Levels, String>> {
        let Some(me) = self.session.account else {
            return Some(Ok(Levels::default()));
        };
        let lists = &self.lists;
        let (Some(names), Some(rooms), Some(seated), Some(order)) =
            (&self.names, &self.rooms, &lists.seated, &lists.order)
        else {
            return lists.failed.values().next().cloned().map(Err);
        };
        let listed = |info: &ChannelInfo| seated.contains(&info.channel.id);
        let mut list = held(rooms.iter(), listed, Some(me), names);
        lists.heads.newest_first(&mut list.dms);
        let mut tree = Tree::of(&list.channels);
        tree.arrange(order);
        let row = |info: &ChannelInfo, name: &str| ListRow {
            item: info.channel.id.clone(),
            title: tag(me, &info.channel.id, name, names),
        };
        let dms: Vec<ListRow> = (list.dms.iter())
            .map(|dm| row(dm.info, &dm.info.channel.name))
            .collect();
        let level = |nodes: &[Node]| -> Vec<FolderRow> {
            (nodes.iter())
                .map(|node| match *node {
                    Node::Room(info) => FolderRow::Item(row(info, label(&info.channel.name))),
                    Node::Folder(at) => {
                        let folder = &tree.folders[at];
                        FolderRow::Folder {
                            path: folder.path.clone(),
                            title: folder.name.to_owned(),
                            own: folder.own.map(|info| info.channel.id.clone()),
                        }
                    }
                })
                .collect()
        };
        let flat = (tree.rooms(&tree.top).into_iter())
            .map(|info| row(info, &info.channel.name))
            .chain(dms.iter().cloned())
            .collect();
        let mut top = level(&tree.top);
        top.extend(dms.into_iter().map(FolderRow::Item));
        let folders = (tree.folders.iter())
            .map(|folder| (folder.path.clone(), level(&folder.nodes)))
            .collect();
        Some(Ok(Levels { flat, top, folders }))
    }

    fn read_order(&mut self, cx: &mut Context<Self>) {
        let signer = self.session.signer.clone();
        if signer.is_empty() {
            self.lists.order = Some(Vec::new());
            return;
        }
        if self.lists.ordering {
            self.lists.order_again = true;
            return;
        }
        self.lists.ordering = true;
        let host = cx.host();
        let read = async move { store::get::<Vec<Entry>>(&host, &super::order_key(&signer)).await };
        self.load_list(
            read,
            |notices, order, cx| {
                notices.lists.ordering = false;
                match order {
                    Ok(order) => {
                        notices.lists.order = Some(order.unwrap_or_default());
                        notices.lists_landed("the room order", cx);
                    }
                    Err(refused) => notices.lists_refused("the room order", &refused, cx),
                }
                if std::mem::take(&mut notices.lists.order_again) {
                    notices.read_order(cx);
                }
            },
            cx,
        );
    }

    // The seats of the account among the rooms as they last landed, read again once they move.
    fn read_seated(&mut self, cx: &mut Context<Self>) {
        let Some(rooms) = self.rooms.clone() else {
            return;
        };
        let current = (self.lists.seated_for.as_ref()).is_some_and(|at| Rc::ptr_eq(at, &rooms));
        if self.lists.seating || current {
            return;
        }
        let Some(principal) = Principal::writer(self.session.account) else {
            return;
        };
        self.lists.seating = true;
        self.lists.seated_for = Some(rooms.clone());
        let channel_ids: Vec<String> = (rooms.iter())
            .filter(|info| !chat::is_direct(&info.channel.id))
            .map(|info| info.channel.id.clone())
            .collect();
        let host = cx.host();
        let read = async move {
            match channel_ids.is_empty() {
                true => Ok(Vec::new()),
                false => {
                    (host.query(chat::ask::Seated {
                        principal,
                        channel_ids,
                    }))
                    .await
                }
            }
        };
        self.load_list(
            read,
            |notices, seated, cx| {
                notices.lists.seating = false;
                match seated {
                    Ok(seated) => {
                        notices.lists.seated = Some(seated.into_iter().collect());
                        notices.lists_landed("the seats", cx);
                    }
                    Err(refused) => {
                        notices.lists.seated_for = None;
                        notices.lists_refused("the seats", &refused, cx);
                    }
                }
            },
            cx,
        );
    }

    fn read_dm_heads(&mut self, cx: &mut Context<Self>) {
        let (Some(me), Some(rooms)) = (self.session.account, self.rooms.clone()) else {
            return;
        };
        let viewer: Vec<Principal> = Principal::writer(Some(me)).into_iter().collect();
        for (id, seq) in self.lists.heads.moved(me, rooms.iter()) {
            let read = newest(cx.host(), id.clone(), seq, viewer.clone());
            let landing = id.clone();
            let task = cx.land(read, move |notices, time, cx| {
                let time = time.unwrap_or_else(|refused| {
                    log_refused(cx, "a direct room's newest message", &refused);
                    None
                });
                if notices.lists.heads.landed(&landing, seq, time) {
                    notices.answer_lists(cx);
                }
            });
            self.lists.heads.reading(&id, seq, task);
        }
    }
}

fn tag(me: u64, room: &str, name: &str, names: &Names) -> String {
    match direct_peer_of(names, me, room) {
        Some(peer) => format!("@{}", names.author(&peer)),
        None => format!("#{name}"),
    }
}
