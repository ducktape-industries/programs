//! Chat's notifier: the names and rooms read once and again as they move, for the sidebar's
//! `notify.lists`, `notify.folder_lists` and `notify.titles` (`lists.rs`). Chat's notices are
//! sidebar's, from attribution's changes, and where each room was read is the host's (README).
use crate::heard::Heard;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::ChannelInfo;
use chat::PageRequest;
use conversations::view::Names;
use view::Notifier;
use view::prelude::*;

pub(crate) fn reads_key(signer: &str) -> String {
    format!("reads/{signer}")
}

pub(crate) fn order_key(signer: &str) -> String {
    format!("{}/order", reads_key(signer))
}

#[derive(Default)]
pub struct ChatNotices {
    session: Session,
    run: u64,
    names: Option<Rc<Names>>,
    accounts: Vec<identity::Account>,
    linked: BTreeMap<conversations::LinkId, String>,
    rooms: Option<Rc<Vec<ChannelInfo>>>,
    moved: Moved,
    stored: conversations::view::Stored,
    reading_rooms: bool,
    lists: lists::Lists,
}

impl Notifier for ChatNotices {
    const NAME: &'static str = "Chat";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Notify,
        Capability::Store,
        Capability::Chain,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |notices, session, cx| match session {
            Ok(session) => notices.session_changed(session, cx),
            Err(refusal) => log_refused(cx, "the session", &refusal),
        })
        .detach();
        cx.follow::<Changes<chat::Chat>>((), |notices, change, cx| match change {
            Ok(change) => notices.chat_changed(Heard::chat(change.as_ref()), cx),
            Err(refusal) => log_refused(cx, "chat's live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<identity::Identity>>((), |notices, change, cx| match change {
            Ok(change) => notices.identity_moved(change.as_ref(), cx),
            Err(refusal) => log_refused(cx, "identity's live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<::conversations::Conversations>>(
            (),
            |notices, change, cx| match change {
                Ok(change) => notices.chat_changed(Heard::talk(change.as_ref()), cx),
                Err(refusal) => log_refused(cx, "conversations' live heads", &refusal),
            },
        )
        .detach();
        cx.follow::<StoreChanges>((), |notices, key, cx| match key {
            Ok(key) => notices.store_changed(&key, cx),
            Err(refusal) => log_refused(cx, "the store's changes", &refusal),
        })
        .detach();
        Self::follow_list_asks(cx);
        Self::default()
    }
}

fn log_refused<T>(cx: &mut Context<T>, what: &str, refusal: &Error) {
    cx.host()
        .log(format!("{}: {what} refused: {refusal}", ChatNotices::NAME));
}

impl ChatNotices {
    fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        let network = (&next.chain_id, next.connected);
        let was = (&self.session.chain_id, self.session.connected);
        let moved_network = network != was;
        let moved_seat =
            (&next.signer, next.account) != (&self.session.signer, self.session.account);
        self.session = next.clone();
        if moved_network {
            *self = Self {
                session: next,
                run: self.run + 1,
                lists: std::mem::take(&mut self.lists).kept(),
                ..Self::default()
            };
            if self.session.connected {
                self.load_stored(cx);
                self.load_names(cx);
                self.load_rooms(cx);
            }
        } else if moved_seat {
            self.lists = std::mem::take(&mut self.lists).kept();
            self.lists_moved(cx);
        }
    }

    fn chat_changed(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        let renamed = conversations::ask::Renamed {
            page: PageRequest::every(),
        };
        if heard.touches(&renamed) {
            self.load_stored(cx);
        }
        self.moved.heard(heard, &self.stored);
        self.load_rooms(cx);
        if self.names.is_none() {
            self.load_names(cx);
        }
    }

    fn store_changed(&mut self, key: &str, cx: &mut Context<Self>) {
        if key == order_key(&self.session.signer) {
            self.order_moved(cx);
        }
    }

    fn load<T: 'static>(
        &self,
        work: impl Future<Output = Result<T, Error>> + 'static,
        land: impl FnOnce(&mut Self, Result<T, Error>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let run = self.run;
        cx.land(work, move |notices, answer, cx| {
            if notices.run == run {
                land(notices, answer, cx);
            }
        })
        .detach();
    }

    fn load_stored(&mut self, cx: &mut Context<Self>) {
        let read = crate::queries::stored(cx.host());
        let landed = |notices: &mut Self, read, cx: &mut Context<Self>| match read {
            Ok(stored) => notices.stored = stored,
            Err(refusal) => log_refused(cx, "the renamed programs", &refusal),
        };
        self.load(read, landed, cx);
    }

    fn load_names(&mut self, cx: &mut Context<Self>) {
        self.read_accounts(cx);
    }

    fn identity_moved(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        let Some(change) = change else {
            return self.load_names(cx);
        };
        for number in identity::written::accounts(&change.keys) {
            let read = cx.host().query(identity::ask::Get { number });
            self.load(
                read,
                move |notices, read, cx| match read {
                    Ok(account) => {
                        if crate::queries::account_put(&mut notices.accounts, number, account) {
                            notices.accounts_named(cx);
                        }
                    }
                    Err(refusal) => log_refused(cx, "an account", &refusal),
                },
                cx,
            );
        }
    }

    fn read_accounts(&mut self, cx: &mut Context<Self>) {
        let read = crate::queries::accounts(cx.host());
        self.load(read, Self::accounts_landed, cx);
    }

    fn accounts_landed(
        &mut self,
        rows: Result<Vec<identity::Account>, Error>,
        cx: &mut Context<Self>,
    ) {
        match rows {
            Ok(rows) => self.accounts = rows,
            Err(refusal) => return self.names_refused(&refusal, cx),
        };
        self.accounts_named(cx);
    }

    fn accounts_named(&mut self, cx: &mut Context<Self>) {
        let names = Names::from_accounts(self.accounts.clone());
        let links = names.links();
        if links.iter().all(|link| self.linked.contains_key(link)) {
            self.names_landed(names, cx);
            return;
        }
        let read = crate::queries::link_names(cx.host(), links);
        self.load(
            read,
            move |notices, read, cx| match read {
                Ok(linked) => {
                    notices.linked = linked;
                    notices.names_landed(names, cx);
                }
                Err(refusal) => notices.names_refused(&refusal, cx),
            },
            cx,
        );
    }

    fn names_landed(&mut self, names: Names, cx: &mut Context<Self>) {
        let names = Rc::new(names.with_links(&self.linked));
        if self.names.as_deref() == Some(&*names) {
            return;
        }
        self.names = Some(names);
        self.lists_landed("the names", cx);
    }

    fn names_refused(&mut self, refusal: &Error, cx: &mut Context<Self>) {
        log_refused(cx, "the names", refusal);
        self.lists_refused("the names", refusal, cx);
    }

    fn load_rooms(&mut self, cx: &mut Context<Self>) {
        if self.reading_rooms {
            return;
        }
        let Some(moved) = self.moved.take(self.rooms.is_some()) else {
            return;
        };
        self.reading_rooms = true;
        let read = read_list(cx.host(), moved.clone());
        self.load(
            read,
            move |notices, read, cx| {
                notices.reading_rooms = false;
                match read {
                    Ok(read) => {
                        let held = notices.rooms.as_deref().cloned();
                        notices.rooms = Some(Rc::new(landed(held, read)));
                        notices.lists_landed("the rooms", cx);
                    }
                    Err(refusal) => {
                        notices.moved.put_back(moved);
                        log_refused(cx, "the rooms", &refusal);
                        notices.lists_refused("the rooms", &refusal, cx);
                        return;
                    }
                }
                notices.load_rooms(cx);
            },
            cx,
        );
    }
}

mod lists;
#[cfg(test)]
mod tests;

#[derive(Clone, Default)]
pub(crate) struct Moved {
    every: bool,
    rooms: BTreeSet<String>,
    heads: BTreeSet<String>,
}

pub(crate) enum ListRead {
    Every(Vec<ChannelInfo>),
    Rooms(
        Vec<(String, Option<ChannelInfo>)>,
        BTreeMap<String, (u64, bool)>,
    ),
}

impl Moved {
    pub(crate) fn heard(&mut self, heard: Heard<'_>, stored: &conversations::view::Stored) {
        match heard {
            Heard::Whole => self.every = true,
            heard => {
                self.rooms
                    .extend(chat::view::channels_written(heard.chat_keys()));
                let heads = conversations::view::heads_written(heard.talk_keys(), stored);
                (self.heads).extend(heads.iter().filter_map(|room| chat::room_of(&room.key())));
            }
        }
    }

    pub(crate) fn every(&mut self) {
        self.every = true;
    }

    pub(crate) fn take(&mut self, held: bool) -> Option<Moved> {
        let moved = std::mem::take(self);
        let every = moved.every || !held;
        (every || !moved.rooms.is_empty() || !moved.heads.is_empty()).then_some(Moved {
            every,
            rooms: moved.rooms,
            heads: moved.heads,
        })
    }

    pub(crate) fn put_back(&mut self, moved: Moved) {
        self.every |= moved.every;
        self.rooms.extend(moved.rooms);
        self.heads.extend(moved.heads);
    }
}

pub(crate) async fn read_list(host: Host, moved: Moved) -> Result<ListRead, Error> {
    if moved.every {
        let every = host
            .query_all(|after| chat::ask::Channels {
                page: PageRequest {
                    after,
                    ..PageRequest::every()
                },
            })
            .await?;
        return Ok(ListRead::Every(listed(&host, every).await?));
    }
    let heads_alone: Vec<String> = moved.heads.difference(&moved.rooms).cloned().collect();
    let mut found = Vec::new();
    for room in moved.rooms {
        let asked = chat::ask::Channel {
            channel_id: room.clone(),
        };
        found.push((room, host.query(asked).await?));
    }
    let held = found.iter().filter_map(|(_, info)| info.clone()).collect();
    let mut listed = listed(&host, held).await?.into_iter();
    let rooms = (found.into_iter())
        .map(|(room, info)| (room, info.and_then(|_| listed.next())))
        .collect();
    Ok(ListRead::Rooms(rooms, heads_of(&host, &heads_alone).await?))
}

async fn heads_of(
    host: &Host,
    rooms: impl IntoIterator<Item = &String>,
) -> Result<BTreeMap<String, (u64, bool)>, Error> {
    let resources: Vec<_> = rooms
        .into_iter()
        .map(|room| crate::place::resource(room))
        .collect();
    if resources.is_empty() {
        return Ok(BTreeMap::new());
    }
    Ok(
        (host.query(conversations::ask::Newest { resources }).await?)
            .into_iter()
            .filter_map(|(room, head, mine)| Some((chat::room_of(&room.key())?, (head, mine))))
            .collect(),
    )
}

pub(crate) async fn listed(
    host: &Host,
    rooms: Vec<::chat::ChannelInfo>,
) -> Result<Vec<ChannelInfo>, Error> {
    let heads = heads_of(host, rooms.iter().map(|info| &info.channel.id)).await?;
    Ok((rooms.into_iter())
        .map(|info| {
            let (head, mine) = heads.get(&info.channel.id).copied().unwrap_or((0, false));
            ChannelInfo::of(info, head, mine)
        })
        .collect())
}

pub(crate) fn landed(held: Option<Vec<ChannelInfo>>, read: ListRead) -> Vec<ChannelInfo> {
    let (rooms, heads) = match read {
        ListRead::Every(every) => return every,
        ListRead::Rooms(rooms, heads) => (rooms, heads),
    };
    let mut list = held.unwrap_or_default();
    for (room, (head, mine)) in heads {
        if let Some(held) = list.iter_mut().find(|held| held.channel.id == room) {
            held.head_seq = head;
            held.head_mine = mine;
        }
    }
    for (room, info) in rooms {
        let at = list.iter().position(|held| held.channel.id == room);
        match (at, info) {
            (Some(at), Some(info)) => list[at] = info,
            (Some(at), None) => {
                list.remove(at);
            }
            (None, Some(info)) => {
                let after = list.iter().position(|held| held.channel.id > room);
                list.insert(after.unwrap_or(list.len()), info);
            }
            (None, None) => {}
        }
    }
    list
}
