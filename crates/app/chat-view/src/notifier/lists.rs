//! Chat's answer to `notify.lists`, `notify.folder_lists`, `notify.titles`, `notify.endings` and
//! `notify.items_of`: the account's rooms in the program's order then its direct rooms newest first,
//! flat or a level at a time, each asked room's title, which are archived, and each address's room.
use std::collections::{BTreeMap, BTreeSet};

use chat_contract::Principal;
use view::methods::{
    AnswerEnded, AnswerFolderList, AnswerItemsOf, AnswerList, AnswerTitles, EndingAsks, FolderAsks,
    FolderRow, ItemsOfAnswer, ListAsks, ListRow, TitleAsks, WatchEndingAsks, WatchFolderAsks,
    WatchItemsOfAsks, WatchListAsks, WatchTitleAsks, refusal,
};
use view::prelude::*;

use super::{ChatNotices, log_refused};
use crate::ChannelInfo;
use crate::names::{direct_peer_of, room_title};
use crate::rooms::{DmHeads, held, newest};
use conversations_contract::view::Names;

// The open asks, and what the session account's list is read from beside the names and rooms.
#[derive(Default)]
pub(super) struct Lists {
    asks: ListAsks,
    folder_asks: FolderAsks,
    title_asks: TitleAsks,
    ending_asks: EndingAsks,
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
            ..Self::default()
        }
    }

    pub(super) fn rooms_named(&self) -> Vec<String> {
        let mut items = self.title_asks.items();
        items.extend(self.ending_asks.items());
        (items.iter())
            .map(|item| room_of(item).to_owned())
            .filter(|room| crate::place::is_room(room))
            .collect()
    }

    fn asked(&self) -> bool {
        !self.asks.is_empty() || !self.folder_asks.is_empty()
    }
}

fn room_of(item: &str) -> &str {
    item.split('/').next().unwrap_or(item)
}

/// The list read whole: flat for `notify.lists`, and as its one level for `notify.folder_lists`,
/// which holds no folders, since where a room sits is the workspace's.
#[derive(Default)]
struct Levels {
    flat: Vec<ListRow>,
    top: Vec<FolderRow>,
}

impl Levels {
    fn level(&self, folder: Option<&str>) -> Vec<FolderRow> {
        match folder {
            None => self.top.clone(),
            Some(_) => Vec::new(),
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
                notices.read_beside(cx);
                notices.answer_titles(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the title asks", &refused),
        })
        .detach();
        cx.follow::<WatchItemsOfAsks>((), |_, asked, cx| match asked {
            Ok(asked) => {
                if let Some(answer) = ItemsOfAnswer::to(&asked, &crate::watch::item_of) {
                    cx.host().notify::<AnswerItemsOf>(answer);
                }
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the item asks", &refused),
        })
        .detach();
        cx.follow::<WatchEndingAsks>((), |notices, asked, cx| match asked {
            Ok(asked) => {
                notices.lists.ending_asks.heard(asked);
                notices.read_beside(cx);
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

    pub(super) fn rooms_landed(&mut self, moved: bool, cx: &mut Context<Self>) {
        let answers_again = self.lists.failed.remove("the rooms").is_some();
        if moved || answers_again {
            self.lists_moved(cx);
        } else if self.lists.asked() {
            self.read_dm_heads(cx);
        }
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

    pub(super) fn lists_moved(&mut self, cx: &mut Context<Self>) {
        self.read_beside(cx);
        self.answer_titles(cx);
        self.answer_endings(cx);
        if !self.lists.asked() {
            return;
        }
        self.read_dm_heads(cx);
        self.answer_lists(cx);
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
        if self.rooms.is_none() {
            return;
        }
        let Some(names) = self.names.clone() else {
            return;
        };
        let me = self.session.account;
        let named: BTreeMap<String, String> = (self.lists.title_asks.items().iter())
            .filter_map(|item| self.room(room_of(item)))
            .map(|info| (info.channel.id.clone(), info.channel.name.clone()))
            .collect();
        let title = |item: &str| {
            let room = room_of(item);
            let name = named.get(room).map(String::as_str);
            room_title(Some(&*names), me, room, name)
        };
        let answers = self.lists.title_asks.answers(&title);
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerTitles>(answer);
        }
    }

    fn answer_endings(&mut self, cx: &mut Context<Self>) {
        let ended: BTreeSet<String> = (self.lists.ending_asks.items().into_iter())
            .filter(|item| {
                let room = self.room(room_of(item));
                room.is_some_and(|info| info.channel.archived)
            })
            .collect();
        let has_ended = |item: &str| ended.contains(item);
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
        let (Some(names), Some(rooms)) = (&self.names, &self.rooms) else {
            return lists.failed.values().next().cloned().map(Err);
        };
        let listed = |info: &ChannelInfo| info.seated;
        let mut list = held(rooms.iter(), listed, Some(me), names);
        lists.heads.newest_first(&mut list.dms);
        let row = |info: &ChannelInfo| ListRow {
            item: info.channel.id.clone(),
            title: tag(me, &info.channel.id, &info.channel.name, names),
        };
        let flat: Vec<ListRow> = (list.channels.iter().copied())
            .chain(list.dms.iter().map(|dm| dm.info))
            .map(row)
            .collect();
        let top = flat.iter().cloned().map(FolderRow::Item).collect();
        Some(Ok(Levels { flat, top }))
    }

    fn read_dm_heads(&mut self, cx: &mut Context<Self>) {
        let (Some(me), Some(rooms)) = (self.session.account, &self.rooms) else {
            return;
        };
        let moved = self.lists.heads.moved(me, rooms);
        let viewer: Vec<Principal> = Principal::writer(Some(me)).into_iter().collect();
        for (id, seq) in moved {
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
