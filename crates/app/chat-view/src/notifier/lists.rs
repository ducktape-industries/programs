//! Chat's answer to `notify.lists`, `notify.folder_lists`, `notify.titles`, `notify.endings` and
//! `notify.items_of`: the account's rooms in the program's order then its direct rooms newest first,
//! flat or a level at a time, each asked room's title, which are archived, and each address's room.
use std::collections::{BTreeMap, BTreeSet};

use view::methods::{
    AnswerEnded, AnswerFolderList, AnswerItemsOf, AnswerList, AnswerTitles, EndingAsks, FolderAsks,
    FolderRow, ItemsOfAnswer, ListAsks, ListRow, TitleAsks, TitleRead, WatchEndingAsks,
    WatchFolderAsks, WatchItemsOfAsks, WatchListAsks, WatchTitleAsks, refusal,
};
use view::prelude::*;

use super::{ChatNotices, log_refused};
use crate::ChannelInfo;
use crate::names::{direct_peer_of, room_title};
use crate::rooms::held;
use view::accounts::Names;

// The open asks, and what the session account's list is read from beside the names and rooms.
#[derive(Default)]
pub(super) struct Lists {
    asks: ListAsks,
    folder_asks: FolderAsks,
    title_asks: TitleAsks,
    ending_asks: EndingAsks,
    /// The rooms the asks name and the list leaves out, as chat last answered them. One that is not
    /// here is still to be read, or its read was refused.
    unlisted: Reread<BTreeMap<String, Option<ChannelInfo>>>,
    spoken: Reread<BTreeMap<String, u64>>,
}

impl Lists {
    pub(super) fn unlisted(&self) -> impl Iterator<Item = &ChannelInfo> {
        let answered = self.unlisted.ready().into_iter();
        answered.flat_map(BTreeMap::values).flatten()
    }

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

    fn asked(&self) -> bool {
        !self.asks.is_empty() || !self.folder_asks.is_empty()
    }

    fn rooms_named(&self) -> BTreeSet<String> {
        let mut items = self.title_asks.items();
        items.extend(self.ending_asks.items());
        items.iter().map(|item| room_of(item).to_owned()).collect()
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
                notices.follow_unlisted(cx);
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
                notices.follow_unlisted(cx);
                notices.answer_endings(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the ending asks", &refused),
        })
        .detach();
    }

    pub(super) fn lists_moved(&mut self, cx: &mut Context<Self>) {
        self.follow_unlisted(cx);
        self.answer_titles(cx);
        self.answer_endings(cx);
        if !self.lists.asked() {
            self.lists.spoken.rest();
            return;
        }
        self.follow_spoken(cx);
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
        if self.rooms.ready().is_none() {
            return;
        }
        let Some(names) = self.names.ready() else {
            return;
        };
        let me = self.session.account;
        let answered = self.rooms_asked(|info| info.channel.name.clone());
        let names_stand =
            matches!(*self.names, Loadable::Ready(_)) & self.names.refused().is_none();
        let title = |item: &str| {
            let room = room_of(item);
            let info = answered.get(room);
            let is_read = match chat_contract::is_direct(room) {
                true if me.is_some_and(|me| holds_the_peer(names, me, room)) => true,
                true => names_stand & info.is_some(),
                false => info.is_some(),
            };
            let name = info.and_then(Option::as_deref);
            match room_title(names, me, room, name) {
                _ if !is_read => TitleRead::Unread,
                None => TitleRead::Untitled,
                Some(title) => TitleRead::Titled(title),
            }
        };
        let answers = self.lists.title_asks.answers(&title);
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerTitles>(answer);
        }
    }

    fn answer_endings(&mut self, cx: &mut Context<Self>) {
        if self.rooms.ready().is_none() {
            return;
        }
        let answered = self.rooms_asked(|info| info.channel.archived);
        let has_ended = |item: &str| Some(answered.get(room_of(item))?.unwrap_or(false));
        let answers = self.lists.ending_asks.answers(&has_ended);
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerEnded>(answer);
        }
    }

    fn levels(&self) -> Option<Result<Levels, String>> {
        let Some(me) = self.session.account else {
            return Some(Ok(Levels::default()));
        };
        let lists = &self.lists;
        let (Some(names), Some(rooms)) = (self.names.ready(), self.rooms.ready()) else {
            return self.unread().map(Err);
        };
        let order_unread = lists.spoken.is_loading();
        if order_unread {
            return None;
        }
        let mut list = held(rooms.iter(), |info| info.seated, Some(me), names);
        list.newest_first(lists.spoken.ready());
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

    fn unread(&self) -> Option<String> {
        let parts = [
            ("the names", self.names.failed()),
            ("the rooms", self.rooms.failed()),
        ];
        (parts.into_iter()).find_map(|(what, refused)| Some(format!("{what}: {}", refused?)))
    }

    /// What `of` says of each room the asks name that chat answered, none of one the network does not
    /// hold.
    fn rooms_asked<T>(&self, of: impl Fn(&ChannelInfo) -> T) -> BTreeMap<String, Option<T>> {
        let asked = self.lists.rooms_named();
        let (rooms, others): (Vec<&String>, _) =
            (asked.iter()).partition(|id| crate::place::is_room(id));
        let mut answered: BTreeMap<String, Option<T>> =
            others.into_iter().map(|id| (id.clone(), None)).collect();
        if let Some(unlisted) = self.lists.unlisted.ready() {
            let room = |id: &String| Some((id.clone(), unlisted.get(id)?.as_ref().map(&of)));
            answered.extend(rooms.into_iter().filter_map(room));
        }
        let listed = self.rooms.ready().into_iter().flatten();
        let listed = listed.filter(|info| asked.contains(&info.channel.id));
        answered.extend(listed.map(|info| (info.channel.id.clone(), Some(of(info)))));
        answered
    }

    fn follow_unlisted(&mut self, cx: &mut Context<Self>) {
        let Some(rooms) = self.rooms.ready() else {
            return;
        };
        let ids = crate::listed::unlisted(rooms, self.lists.rooms_named());
        if ids.is_empty() {
            self.lists.unlisted = Reread::default();
            return;
        }
        let asked = chat_contract::ask::RoomsOf {
            reader: self.reader(),
            ids: ids.iter().cloned().collect(),
        };
        cx.stand(
            self,
            |notices| &mut notices.lists.unlisted,
            asked,
            move |rooms| crate::listed::answered(&ids, rooms),
            |notices, cx| {
                let unlisted = &notices.lists.unlisted;
                if let Some(refusal) = unlisted.failed().or(unlisted.refused()) {
                    log_refused(cx, "the rooms the asks name", refusal);
                }
                notices.name_peers(cx);
                notices.answer_titles(cx);
                notices.answer_endings(cx);
            },
        );
    }

    fn follow_spoken(&mut self, cx: &mut Context<Self>) {
        let (Some(me), Some(rooms)) = (self.session.account, self.rooms.ready()) else {
            return;
        };
        let Some(asked) = crate::rooms::spoken_ask(me, rooms) else {
            self.lists.spoken = Reread::default();
            return;
        };
        cx.stand(
            self,
            |notices| &mut notices.lists.spoken,
            asked,
            crate::queries::spoken_by_room,
            |notices, cx| {
                let spoken = &notices.lists.spoken;
                if let Some(refusal) = spoken.failed().or(spoken.refused()) {
                    log_refused(cx, "when each direct room was last spoken in", refusal);
                }
                notices.answer_lists(cx);
            },
        );
    }
}

fn holds_the_peer(names: &Names, me: u64, room: &str) -> bool {
    let peer = direct_peer_of(names, me, room).and_then(|peer| peer.account());
    peer.is_some_and(|peer| names.holds(peer))
}

fn tag(me: u64, room: &str, name: &str, names: &Names) -> String {
    match direct_peer_of(names, me, room) {
        Some(peer) => format!("@{}", names.author(&peer)),
        None => format!("#{name}"),
    }
}
