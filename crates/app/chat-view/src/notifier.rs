//! Chat's notifier: one reader per account it tells (the session's, or each `recipient.list` names),
//! over names and rooms read once; `conversations::notice::why` says what is meant for a reader, `asks.rs`
//! its asks and badge, and its store what was announced, so a run posts once (README).
use crate::heard::Heard;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::ChannelInfo;
use chat::{PageRequest, Principal};
use conversations::notice::Why;
use conversations::view::Names;
use conversations::{Followed, MsgRow, Notices};
use view::methods::{
    NoticeWorded, NotifyOpened, NotifyOpening, NotifySealed, RecipientList, refusal,
};
use view::prelude::*;
use view::{Entity, Notifier, store};

use crate::links;
use crate::message::message_body;
use crate::names::direct_peer_of;

pub(crate) fn reads_key(signer: &str) -> String {
    format!("reads/{signer}")
}

pub(crate) fn order_key(signer: &str) -> String {
    format!("{}/order", reads_key(signer))
}

fn notified_key(signer: &str) -> String {
    format!("notified/{signer}")
}

fn since_key(signer: &str) -> String {
    format!("unread-since/{signer}")
}

/// Chat's notifier: the names and rooms every reader shares, and a reader for each account it
/// tells.
#[derive(Default)]
pub struct ChatNotices {
    session: Session,
    fanned: bool,
    hosting: Hosting,
    run: u64,
    names: Option<Rc<Names>>,
    accounts: view::LiveAll<identity::Account>,
    linked: BTreeMap<conversations::LinkId, String>,
    rooms: Option<Rc<Vec<ChannelInfo>>>,
    moved: Moved,
    reading_rooms: bool,
    screen: Rc<BTreeSet<String>>,
    readers: BTreeMap<(String, Option<u64>), Entity<Reader>>,
    lists: lists::Lists,
}

/// What every reader shares: the names, the rooms and what is on screen.
#[derive(Clone, Default)]
struct Shared {
    names: Option<Rc<Names>>,
    rooms: Option<Rc<Vec<ChannelInfo>>>,
    screen: Rc<BTreeSet<String>>,
}

enum Hosting {
    Asking(Option<Vec<Session>>),
    Known(Posting),
}

/// Which of the notice posts this host takes beside `notify.post`.
#[derive(Clone, Copy, Default)]
struct Posting {
    about: bool,
    sealed: bool,
}

impl Default for Hosting {
    fn default() -> Self {
        Self::Asking(None)
    }
}

/// One account's notices: where it read, what it chose, and what was counted and announced.
#[derive(Default)]
pub(crate) struct Reader {
    host: Host,
    posting: Posting,
    session: Session,
    run: u64,
    names: Option<Rc<Names>>,
    rooms: Option<Rc<Vec<ChannelInfo>>>,
    screen: Rc<BTreeSet<String>>,
    reads: Option<BTreeMap<String, u64>>,
    places: Option<BTreeMap<String, conversations::ReadPosition>>,
    announced: Option<Option<BTreeMap<String, u64>>>,
    saved: Option<BTreeMap<String, u64>>,
    since: Option<BTreeMap<String, u64>>,
    choices: Option<BTreeMap<String, Choice>>,
    counted: BTreeMap<String, Count>,
    reading: BTreeMap<String, u64>,
    counting: BTreeSet<String>,
    unsure: BTreeSet<String>,
    unreadable: BTreeSet<String>,
    badge: Option<i64>,
    whole: bool,
    dirty: BTreeSet<String>,
    unsaved: bool,
    at_screen: bool,
    in_app_since: Option<BTreeMap<String, u64>>,
    begun: Option<BTreeMap<String, u64>>,
    seals: crate::member::Slot,
    meant_told: BTreeSet<String>,
}

// The rooms holding what is meant for a reader's seat, told each time they move.
pub(crate) struct MeantRooms {
    seat: (String, Option<u64>),
    rooms: BTreeSet<String>,
}

impl EventEmitter<MeantRooms> for Reader {}

fn heads(rooms: &[ChannelInfo]) -> BTreeMap<String, u64> {
    rooms
        .iter()
        .map(|info| (info.channel.id.clone(), info.head_seq))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Count {
    cursor: u64,
    to: u64,
    meant: i64,
    position: conversations::ReadPosition,
}

impl Notifier for ChatNotices {
    const NAME: &'static str = "Chat";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Notify,
        Capability::Store,
        Capability::Recipient,
        Capability::Chain,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |notices, session, cx| match session {
            Ok(session) => notices.session_changed(session, cx),
            Err(refusal) => log_refused(cx, "the session", &refusal),
        })
        .detach();
        cx.follow::<RecipientList>((), |notices, recipients, cx| match recipients {
            Ok(recipients) => notices.recipients_changed(recipients, cx),
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the recipients", &refused),
        })
        .detach();
        cx.follow::<Changes<chat::Chat>>((), |notices, change, cx| match change {
            Ok(change) => notices.chat_changed(Heard::chat(change.as_ref()), cx),
            Err(refusal) => log_refused(cx, "chat's live heads", &refusal),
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
        cx.follow::<HostScreen>((), |notices, routes, cx| match routes {
            Ok(routes) => notices.screen_changed(routes, cx),
            Err(refusal) => log_refused(cx, "the screen", &refusal),
        })
        .detach();
        cx.follow::<NotifyOpening>((), |notices, carried, cx| match carried {
            Ok(carried) => notices.open_carried(carried, cx),
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the notices to open here", &refused),
        })
        .detach();
        Self::follow_list_asks(cx);
        let hosted = cx.host().hosted();
        cx.spawn(async move |this, cx| {
            let hosted = hosted.await;
            let takes = |kind: &str| hosted.as_ref().is_some_and(|hosted| hosted.has(kind));
            let posting = Posting {
                about: takes(<NotifyPostAbout as view::methods::Method>::KIND),
                sealed: takes(<NotifySealed as view::methods::Method>::KIND),
            };
            let _ = this.update(cx, |notices, cx| notices.hosted(posting, cx));
        })
        .detach();
        Self::default()
    }
}

fn log_refused<T>(cx: &mut Context<T>, what: &str, refusal: &Error) {
    cx.host()
        .log(format!("{}: {what} refused: {refusal}", ChatNotices::NAME));
}

impl ChatNotices {
    fn open_carried(&mut self, carried: Notification, cx: &mut Context<Self>) {
        let reader = (self.readers.values().next().cloned()).filter(|_| !self.fanned);
        let Some(reader) = reader else {
            cx.host().notify::<NotifyOpened>(NoticeWorded {
                tag: carried.tag,
                link: carried.link,
                notice: None,
            });
            return;
        };
        reader.update(cx, |reader, cx| reader.open_carried(carried, cx));
    }

    fn shared(&self) -> Shared {
        Shared {
            names: self.names.clone(),
            rooms: self.rooms.clone(),
            screen: self.screen.clone(),
        }
    }

    fn hosted(&mut self, posting: Posting, cx: &mut Context<Self>) {
        let held = std::mem::replace(&mut self.hosting, Hosting::Known(posting));
        if let Hosting::Asking(Some(sessions)) = held {
            self.seat(sessions, cx);
        }
    }

    fn each_reader(
        &self,
        cx: &mut Context<Self>,
        mut each: impl FnMut(&mut Reader, &mut Context<Reader>),
    ) {
        for reader in self.readers.values() {
            reader.update(cx, |reader, cx| each(reader, cx));
        }
    }

    fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        let network = (&next.chain_id, next.connected);
        let was = (&self.session.chain_id, self.session.connected);
        let moved_network = network != was;
        let moved_seat =
            (&next.signer, next.account) != (&self.session.signer, self.session.account);
        self.session = next.clone();
        if moved_network {
            *self = Self {
                session: next.clone(),
                fanned: self.fanned,
                hosting: std::mem::take(&mut self.hosting),
                run: self.run + 1,
                screen: std::mem::take(&mut self.screen),
                lists: std::mem::take(&mut self.lists).kept(),
                readers: std::mem::take(&mut self.readers),
                ..Self::default()
            };
            if self.session.connected {
                self.load_names(cx);
                self.load_rooms(cx);
            }
        } else if moved_seat {
            self.lists = std::mem::take(&mut self.lists).kept();
            self.lists_moved(cx);
        }
        if !self.fanned {
            self.seat(vec![next], cx);
        }
    }

    fn recipients_changed(&mut self, recipients: Vec<Session>, cx: &mut Context<Self>) {
        if !self.fanned {
            self.fanned = true;
            self.readers.clear();
        }
        let recipients = recipients
            .into_iter()
            .filter(|recipient| recipient.account.is_some())
            .collect();
        self.seat(recipients, cx);
    }

    fn seat(&mut self, sessions: Vec<Session>, cx: &mut Context<Self>) {
        let posting = match &mut self.hosting {
            Hosting::Known(posting) => *posting,
            Hosting::Asking(held) => {
                *held = Some(sessions);
                return;
            }
        };
        let wanted: BTreeMap<(String, Option<u64>), Session> = sessions
            .into_iter()
            .map(|session| ((session.signer.clone(), session.account), session))
            .collect();
        self.readers.retain(|seat, _| wanted.contains_key(seat));
        let shared = self.shared();
        for (seat, session) in wanted {
            let reader = match self.readers.get(&seat) {
                Some(reader) => reader.clone(),
                None => {
                    let host = match (self.fanned, session.account) {
                        (true, Some(account)) => cx.host().for_recipient(account),
                        _ => cx.host(),
                    };
                    let at_screen = !self.fanned;
                    let reader = cx.new(|_| Reader {
                        host,
                        posting,
                        at_screen,
                        ..Reader::default()
                    });
                    cx.subscribe(&reader, |notices, _, meant, cx| {
                        notices.meant_moved(meant, cx)
                    })
                    .detach();
                    self.readers.insert(seat, reader.clone());
                    reader
                }
            };
            let shared = shared.clone();
            reader.update(cx, |reader, cx| reader.session_changed(session, shared, cx));
        }
    }

    fn chat_changed(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        self.moved.heard(heard);
        self.load_rooms(cx);
        if self.names.is_none() {
            self.load_names(cx);
        }
        self.each_reader(cx, |reader, cx| {
            if let Some(me) = reader.session.account
                && choices_moved(heard, me)
            {
                reader.load_choices(cx);
            }
        });
    }

    fn store_changed(&mut self, key: &str, cx: &mut Context<Self>) {
        if key == order_key(&self.session.signer) {
            self.order_moved(cx);
        }
        self.each_reader(cx, |reader, cx| {
            if key == crate::read::key(&reader.session.signer) {
                reader.load_places(cx);
            }
        });
    }

    fn screen_changed(&mut self, routes: Vec<String>, cx: &mut Context<Self>) {
        self.screen = Rc::new(routes.into_iter().collect());
        let screen = self.screen.clone();
        self.each_reader(cx, |reader, cx| reader.screen_changed(screen.clone(), cx));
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

    fn load_names(&mut self, cx: &mut Context<Self>) {
        cx.live_all(
            self,
            |notices| &mut notices.accounts,
            |after| identity::ask::List {
                page: identity::PageRequest {
                    after,
                    ..identity::PageRequest::every()
                },
            },
            Self::accounts_landed,
            Self::read_accounts,
        );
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
        let rows = match rows {
            Ok(rows) => rows,
            Err(refusal) => return self.names_refused(&refusal, cx),
        };
        let names = Names::from_accounts(rows);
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
        self.names = Some(names.clone());
        self.lists_landed("the names", cx);
        self.each_reader(cx, |reader, cx| reader.names_landed(names.clone(), cx));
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
            move |notices, read, cx| match read {
                Ok(read) => notices.rooms_landed(read, cx),
                Err(refusal) => {
                    notices.reading_rooms = false;
                    notices.moved.put_back(moved);
                    log_refused(cx, "the rooms", &refusal);
                    notices.lists_refused("the rooms", &refusal, cx);
                }
            },
            cx,
        );
    }

    fn rooms_landed(&mut self, read: ListRead, cx: &mut Context<Self>) {
        let head_of = |rooms: &Option<Rc<Vec<ChannelInfo>>>, room: &str| {
            (rooms.as_deref().into_iter().flatten())
                .find(|info| info.channel.id == room)
                .map_or(0, |info| info.head_seq)
        };
        let moved: Option<Vec<(String, u64, u64)>> = match &read {
            ListRead::Every(_) => None,
            ListRead::Rooms(rooms, heads) => {
                let held = |room: &str| {
                    (self.rooms.as_deref().into_iter().flatten())
                        .any(|info| info.channel.id == room)
                };
                let rows = rooms.iter().map(|(room, info)| {
                    let head = info.as_ref().map_or(0, |info| info.head_seq);
                    (room.clone(), head_of(&self.rooms, room), head)
                });
                let heads = (heads.iter())
                    .filter(|(room, _)| held(room))
                    .map(|(room, head)| (room.clone(), head_of(&self.rooms, room), *head));
                Some(rows.chain(heads).collect())
            }
        };
        let rooms = Rc::new(landed(self.rooms.as_deref().cloned(), read));
        self.rooms = Some(rooms.clone());
        self.lists_landed("the rooms", cx);
        let Some(moved) = moved else {
            self.each_reader(cx, |reader, cx| {
                reader.rooms_moved(rooms.clone(), true, Vec::new(), cx);
            });
            return self.rooms_told(cx);
        };
        let (grown, still): (Vec<_>, Vec<_>) = moved
            .into_iter()
            .partition(|(_, was, head)| self.fanned && head > was);
        let still: Vec<String> = still.into_iter().map(|(room, _, _)| room).collect();
        self.each_reader(cx, |reader, cx| {
            reader.rooms_moved(rooms.clone(), false, still.clone(), cx)
        });
        if grown.is_empty() {
            return self.rooms_told(cx);
        }
        let host = cx.host();
        let asked = async move {
            let mut concerned = Vec::new();
            for (room, was, head) in grown {
                let accounts = host
                    .query_all(|cursor| conversations::ask::Concerned {
                        resource: crate::place::resource(&room),
                        after: was,
                        page: PageRequest {
                            after: cursor,
                            ..PageRequest::every()
                        },
                    })
                    .await?;
                concerned.push((room, head, accounts.into_iter().collect::<BTreeSet<u64>>()));
            }
            Ok(concerned)
        };
        self.load(
            asked,
            |notices, concerned, cx| {
                match concerned {
                    Ok(concerned) => notices.tell_concerned(concerned, cx),
                    Err(refusal) => {
                        log_refused(cx, "who the new messages concern", &refusal);
                        notices.moved.every();
                    }
                }
                notices.rooms_told(cx);
            },
            cx,
        );
    }

    fn tell_concerned(
        &mut self,
        concerned: Vec<(String, u64, BTreeSet<u64>)>,
        cx: &mut Context<Self>,
    ) {
        let Some(rooms) = self.rooms.clone() else {
            return;
        };
        self.each_reader(cx, |reader, cx| {
            let Some(me) = reader.session.account else {
                return;
            };
            let mut dirty = Vec::new();
            for (room, head, accounts) in &concerned {
                match accounts.contains(&me) {
                    true => dirty.push(room.clone()),
                    false => reader.passed(room, *head),
                }
            }
            reader.rooms_moved(rooms.clone(), false, dirty, cx);
        });
    }

    fn rooms_told(&mut self, cx: &mut Context<Self>) {
        self.reading_rooms = false;
        self.load_rooms(cx);
    }

    #[cfg(test)]
    fn meant(&self) -> i64 {
        self.readers
            .values()
            .map(|reader| reader.read(|reader| reader.meant()))
            .sum()
    }
}

impl Reader {
    fn session_changed(&mut self, next: Session, shared: Shared, cx: &mut Context<Self>) {
        let reader = (&next.signer, &next.chain_id, next.account, next.connected);
        let was = (
            &self.session.signer,
            &self.session.chain_id,
            self.session.account,
            self.session.connected,
        );
        if reader == was {
            self.session = next;
            return;
        }
        *self = Self {
            host: self.host.clone(),
            session: next,
            run: self.run + 1,
            names: shared.names,
            rooms: shared.rooms,
            screen: shared.screen,
            posting: self.posting,
            badge: self.badge,
            whole: true,
            ..Self::default()
        };
        self.begun = self.rooms.as_deref().map(|rooms| heads(rooms));
        if !self.session.connected || self.session.signer.is_empty() {
            return self.settle_badge(cx);
        }
        self.load_places(cx);
        self.load_announced(cx);
        self.load_since(cx);
        self.load_choices(cx);
    }

    fn names_landed(&mut self, names: Rc<Names>, cx: &mut Context<Self>) {
        self.whole |= self.names.is_none();
        self.names = Some(names);
        self.settle(cx);
    }

    fn rooms_moved(
        &mut self,
        rooms: Rc<Vec<ChannelInfo>>,
        whole: bool,
        dirty: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        let archived = archived_since(self.rooms.as_deref(), &rooms);
        self.whole |= whole || self.rooms.is_none();
        if self.begun.is_none() {
            self.begun = Some(heads(&rooms));
        }
        self.rooms = Some(rooms);
        self.dirty.extend(dirty);
        for (room, head) in archived {
            self.withdraw_archived(room, head, cx);
        }
        self.settle(cx);
    }

    fn passed(&mut self, room: &str, head: u64) {
        if self.reading.contains_key(room) {
            return;
        }
        let Some(Some(announced)) = &mut self.announced else {
            return;
        };
        let was = announced.get(room).copied().unwrap_or(0);
        if was < head {
            announced.insert(room.to_owned(), head);
            self.unsaved = true;
        }
        if let Some(count) = self.counted.get_mut(room) {
            count.to = count.to.max(head);
        }
    }

    fn screen_changed(&mut self, screen: Rc<BTreeSet<String>>, cx: &mut Context<Self>) {
        self.screen = screen;
        self.whole = true;
        self.settle(cx);
    }

    fn load<T: 'static>(
        &self,
        work: impl Future<Output = Result<T, Error>> + 'static,
        land: impl FnOnce(&mut Self, Result<T, Error>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let run = self.run;
        cx.land(work, move |reader, answer, cx| {
            if reader.run == run {
                land(reader, answer, cx);
            }
        })
        .detach();
    }

    fn load_places(&mut self, cx: &mut Context<Self>) {
        let asked = crate::read::load_positions(self.host.clone(), self.session.signer.clone());
        self.load(
            asked,
            |reader, loaded, cx| {
                match loaded {
                    Ok((places, _)) => {
                        match &reader.places {
                            Some(held) => reader.dirty.extend(moved_places(held, &places)),
                            None => reader.whole = true,
                        }
                        reader.reads = Some(
                            places
                                .iter()
                                .map(|(room, position)| (room.clone(), position.timeline))
                                .collect(),
                        );
                        reader.places = Some(places);
                    }
                    Err(refusal) => log_refused(cx, "the read positions", &refusal),
                }
                reader.settle(cx);
            },
            cx,
        );
    }

    fn load_announced(&mut self, cx: &mut Context<Self>) {
        let kept =
            store::get::<BTreeMap<String, u64>>(&self.host, &notified_key(&self.session.signer));
        self.load(
            kept,
            |reader, kept, cx| {
                let kept = kept.unwrap_or_else(|refusal| {
                    log_refused(cx, "what was announced", &refusal);
                    None
                });
                reader.saved = kept.clone();
                reader.announced = Some(kept);
                reader.whole = true;
                reader.settle(cx);
            },
            cx,
        );
    }

    fn load_since(&mut self, cx: &mut Context<Self>) {
        let since =
            store::get::<BTreeMap<String, u64>>(&self.host, &since_key(&self.session.signer));
        self.load(
            since,
            |reader, since, cx| {
                let since = since.unwrap_or_else(|refusal| {
                    log_refused(cx, "where the badge counts from", &refusal);
                    None
                });
                reader.since = Some(since.unwrap_or_default());
                reader.whole = true;
                reader.settle(cx);
            },
            cx,
        );
    }

    fn load_choices(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.session.account else {
            return;
        };
        self.load(
            choices(self.host.clone(), me),
            |reader, choices, cx| {
                let choices = choices.unwrap_or_else(|refusal| {
                    log_refused(cx, "the reader's choices", &refusal);
                    BTreeMap::new()
                });
                reader.whole |= reader.choices.is_none();
                let was = reader.choices.take().unwrap_or_default();
                for room in was.keys().chain(choices.keys()) {
                    if was.get(room) == choices.get(room) {
                        continue;
                    }
                    reader.dirty.insert(room.clone());
                    if let Some(count) = reader.counted.get_mut(room) {
                        *count = Count {
                            to: count.cursor,
                            meant: 0,
                            ..count.clone()
                        };
                    }
                }
                reader.choices = Some(choices);
                reader.settle(cx);
            },
            cx,
        );
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.session.account else {
            return self.settle_badge(cx);
        };
        let (Some(_), Some(rooms), Some(reads), Some(places), Some(kept), Some(_), Some(since)) = (
            &self.names,
            &self.rooms,
            &self.reads,
            &self.places,
            &mut self.announced,
            &self.choices,
            &mut self.since,
        ) else {
            return;
        };
        let whole = std::mem::take(&mut self.whole);
        let dirty = std::mem::take(&mut self.dirty);
        let first = kept.is_none();
        let announced = kept.get_or_insert_with(BTreeMap::new);
        let mut since_moved = false;
        let mut seen = BTreeSet::new();
        let mut due = Vec::new();
        let mut uncounted = Vec::new();
        let first_settle_of_this_run = self.in_app_since.is_none();
        let in_app_since = self.in_app_since.get_or_insert_with(BTreeMap::new);
        for info in rooms.iter() {
            if self.at_screen {
                let arrived_before = match first_settle_of_this_run {
                    true => info.head_seq,
                    false => 0,
                };
                in_app_since
                    .entry(info.channel.id.clone())
                    .or_insert(arrived_before);
            }
            if !whole && !dirty.contains(&info.channel.id) {
                continue;
            }
            let (room, head) = (info.channel.id.clone(), info.head_seq);
            seen.insert(room.clone());
            let kept = reads.get(&room).copied();
            let held = announced.get(&room).copied();
            let counted_from = match (held, first) {
                (Some(was), _) => was,
                (None, true) => head,
                (None, false) => 0,
            };
            let floor = (self.begun.as_ref())
                .and_then(|begun| begun.get(&room).copied())
                .unwrap_or(0);
            let was = counted_from.max(floor);
            if held != Some(was) {
                announced.insert(room.clone(), was);
                self.unsaved = true;
            }
            let start = match kept {
                Some(cursor) => {
                    since_moved |= since.remove(&room).is_some();
                    cursor
                }
                None => match since.get(&room) {
                    Some(&start) => start,
                    None => {
                        since.insert(room.clone(), counted_from);
                        since_moved = true;
                        counted_from
                    }
                },
            };
            let mut position = places
                .get(&room)
                .cloned()
                .unwrap_or_else(|| conversations::ReadPosition::at(start));
            if let Some(previous) = self.counted.get(&room) {
                position.advance(None, previous.position.timeline);
                for (&root, &cursor) in &previous.position.threads {
                    position.advance(Some(root), cursor);
                }
            }
            for route in self.screen.iter() {
                if let Some((shown, seq)) = links::route_target(route) {
                    let selected = shown == room;
                    if selected {
                        position.advance((seq != 0).then_some(seq), head);
                    }
                }
            }
            let count = self.counted.entry(room.clone()).or_insert(Count {
                cursor: position.since,
                to: 0,
                meant: 0,
                position: position.clone(),
            });
            if count.position != position {
                *count = Count {
                    cursor: position.since,
                    to: 0,
                    meant: 0,
                    position: position.clone(),
                };
            }
            let pending = self.counting.contains(&room);
            let unsure = self.unsure.contains(&room);
            let unreadable = self.unreadable.contains(&room);
            let queued = head > count.to && !pending && !unsure && !unreadable;
            if queued {
                uncounted.push((room.clone(), position));
            }
            let news = was.max(count.cursor);
            let handled = head <= news || self.reading.contains_key(&room);
            if handled {
                continue;
            }
            let counting = pending || queued;
            if counting {
                continue;
            }
            if announced.insert(room.clone(), head) != Some(head) {
                self.unsaved = true;
            }
            if info.channel.archived {
                self.unsure.remove(&room);
                continue;
            }
            let due_now = count.meant > 0 || unsure;
            if due_now {
                self.unsure.remove(&room);
                due.push((room, news, head));
            }
        }
        let gone: Vec<String> = match whole {
            true => since
                .keys()
                .filter(|room| !seen.contains(*room))
                .cloned()
                .collect(),
            false => dirty.difference(&seen).cloned().collect(),
        };
        for room in gone {
            since_moved |= since.remove(&room).is_some();
        }
        if since_moved {
            store::set(&self.host, &since_key(&self.session.signer), Some(&*since));
        }
        if !uncounted.is_empty() {
            self.count(uncounted, me, cx);
        }
        for (room, news, head) in due {
            self.read(room, news, head, me, cx);
        }
        self.save_announced();
        self.tell_meant(cx);
        self.settle_badge(cx);
    }

    fn tell_meant(&mut self, cx: &mut Context<Self>) {
        let meant: BTreeSet<String> = (self.counted.iter())
            .filter(|(_, count)| count.meant > 0)
            .map(|(room, _)| room.clone())
            .collect();
        if meant != self.meant_told {
            self.meant_told = meant.clone();
            let seat = (self.session.signer.clone(), self.session.account);
            cx.emit(MeantRooms { seat, rooms: meant });
        }
    }

    fn count(
        &mut self,
        rooms: Vec<(String, conversations::ReadPosition)>,
        me: u64,
        cx: &mut Context<Self>,
    ) {
        self.counting
            .extend(rooms.iter().map(|(room, _)| room.clone()));
        let asked = self.host.query(conversations::ask::ReadCounts {
            account: me,
            places: crate::read::resource_places(&rooms),
        });
        self.load(
            asked,
            move |reader, result, cx| {
                for (room, _) in &rooms {
                    reader.counting.remove(room);
                    reader.dirty.insert(room.clone());
                }
                match result {
                    Ok(counts) => {
                        let counted_in: Vec<String> = (counts.iter())
                            .filter_map(|count| chat::room_of(&count.root_key))
                            .collect();
                        for (room, _) in &rooms {
                            if !counted_in.contains(room) {
                                reader.unreadable.insert(room.clone());
                            }
                        }
                        for (room, counted) in counted_in.into_iter().zip(counts) {
                            let Some((_, position)) =
                                rooms.iter().find(|(asked, _)| *asked == room)
                            else {
                                continue;
                            };
                            if let Some(count) = reader.counted.get_mut(&room) {
                                let current = count.position == *position;
                                if current {
                                    count.to = counted.to;
                                    count.meant = counted.meant as i64;
                                }
                            }
                        }
                    }
                    Err(refusal) => {
                        log_refused(cx, "the unread timeline and thread counts", &refusal);
                        reader
                            .unsure
                            .extend(rooms.iter().map(|(room, _)| room.clone()));
                    }
                }
                reader.settle(cx);
            },
            cx,
        );
    }

    fn read(&mut self, room: String, from: u64, head: u64, me: u64, cx: &mut Context<Self>) {
        let asked = unread_rows(self.host.clone(), room.clone(), (from, head), me);
        self.reading.insert(room.clone(), from);
        self.unsaved = true;
        self.load(
            asked,
            move |reader, read, cx| {
                reader.reading.remove(&room);
                reader.unsaved = true;
                reader.dirty.insert(room.clone());
                let (rows, followed) = match read {
                    Ok(read) => read,
                    Err(refusal) => {
                        log_refused(cx, "the new messages", &refusal);
                        if let Some(Some(announced)) = &mut reader.announced {
                            announced.insert(room.clone(), from);
                        }
                        return;
                    }
                };
                let empty = Names::default();
                let names = reader.names.as_deref().unwrap_or(&empty);
                let name = reader.room_name(&room);
                let title = tag(me, &room, &name, names);
                let meant = match reader.archived(&room) {
                    true => Vec::new(),
                    false => reader.meant_rows(&room, &rows, (from, head), me, &followed),
                };
                let position = reader
                    .counted
                    .get(&room)
                    .map(|count| count.position.clone())
                    .unwrap_or_else(|| conversations::ReadPosition::at(from));
                let mut sealed = Vec::new();
                for (row, why) in meant {
                    let read = position.has_read(row) || place_on_screen(&reader.screen, row);
                    if read {
                        continue;
                    }
                    let post = notice(row, why, me, &name, &reader.session.chain_id, names);
                    match crate::member::sealed_row(row) {
                        true => sealed.push((row.seq, post)),
                        false => tell(
                            &reader.host,
                            reader.posting.about,
                            post,
                            &room,
                            title.clone(),
                        ),
                    }
                }
                for (seq, post) in sealed {
                    reader.post_opened(room.clone(), seq, post, title.clone(), me, cx);
                }
                reader.settle(cx);
            },
            cx,
        );
    }

    fn post_opened(
        &mut self,
        channel: String,
        seq: u64,
        post: Notification,
        title: String,
        me: u64,
        cx: &mut Context<Self>,
    ) {
        let host = self.host.clone();
        let slot = self.seals.clone();
        let item = channel.clone();
        let opened =
            async move { crate::member::opened_post(&host, &slot, me, &channel, seq).await };
        cx.land(opened, move |reader, opened, cx| {
            let mut post = post;
            let opened = match opened {
                Ok(opened) => opened,
                Err(refused) => {
                    if refused.code != refusal::NO_SECRET_STORE {
                        log_refused(cx, "a sealed post", &refused);
                    }
                    None
                }
            };
            match opened {
                Some(blocks) => {
                    post.body = reader.said(&blocks);
                    tell(&reader.host, reader.posting.about, post, &item, title);
                }
                None => tell_unopened(&reader.host, reader.posting, post, &item, title),
            }
        })
        .detach();
    }

    fn open_carried(&mut self, carried: Notification, cx: &mut Context<Self>) {
        let route = links::room_route(&self.session.chain_id, &carried.link);
        let (Some(me), Some((channel, seq))) = (self.session.account, route) else {
            self.host.notify::<NotifyOpened>(NoticeWorded {
                tag: carried.tag,
                link: carried.link,
                notice: None,
            });
            return;
        };
        let host = self.host.clone();
        let slot = self.seals.clone();
        let opened =
            async move { crate::member::opened_post(&host, &slot, me, &channel, seq).await };
        cx.land(opened, move |reader, opened, cx| {
            let opened = match opened {
                Ok(opened) => opened,
                Err(refused) => {
                    log_refused(cx, "a sealed post brought here", &refused);
                    None
                }
            };
            let notice = opened.map(|blocks| Notification {
                body: reader.said(&blocks),
                ..carried.clone()
            });
            reader.host.notify::<NotifyOpened>(NoticeWorded {
                tag: carried.tag,
                link: carried.link,
                notice,
            });
        })
        .detach();
    }

    fn said(&self, blocks: &[conversations::Block]) -> String {
        let empty = Names::default();
        message_body(blocks, self.names.as_deref().unwrap_or(&empty))
    }

    fn archived(&self, room: &str) -> bool {
        (self.rooms.as_deref().into_iter().flatten())
            .any(|info| info.channel.id == room && info.channel.archived)
    }

    fn room_name(&self, room: &str) -> String {
        (self.rooms.as_deref().into_iter().flatten())
            .find(|info| info.channel.id == room)
            .map(|info| info.channel.name.clone())
            .unwrap_or_default()
    }

    fn meant_rows<'a>(
        &self,
        room: &str,
        rows: &'a [MsgRow],
        (from, head): (u64, u64),
        me: u64,
        followed: &Followed,
    ) -> Vec<(&'a MsgRow, Why)> {
        let choice = (self.choices.iter().flatten())
            .find_map(|(chosen, choice)| (chosen.as_str() == room).then_some(*choice))
            .unwrap_or_default();
        let in_app_since = (self.in_app_since.as_ref())
            .and_then(|since| since.get(room))
            .copied();
        rows.iter()
            .filter(|row| row.seq > from && row.seq <= head)
            .filter_map(|row| {
                let reader_in_app = in_app_since.is_some_and(|since| row.seq > since);
                let why = notification_reason(row, me, followed, choice, reader_in_app)?;
                Some((row, why))
            })
            .collect()
    }

    fn withdraw_archived(&mut self, room: String, head: u64, cx: &mut Context<Self>) {
        let Some(me) = self.session.account else {
            return;
        };
        let position = (self.counted.get(&room).map(|count| count.position.clone()))
            .or_else(|| self.places.as_ref()?.get(&room).cloned())
            .unwrap_or_else(|| conversations::ReadPosition::at(head));
        if head <= position.since {
            return;
        }
        let unread = (position.since, head);
        let asked = unread_rows(self.host.clone(), room.clone(), unread, me);
        self.load(
            asked,
            move |reader, read, cx| {
                let (rows, followed) = match read {
                    Ok(read) => read,
                    Err(refusal) => return log_refused(cx, "an archived room's notices", &refusal),
                };
                let empty = Names::default();
                let names = reader.names.as_deref().unwrap_or(&empty);
                let place = tag(me, &room, &reader.room_name(&room), names);
                let meant = reader.meant_rows(&room, &rows, unread, me, &followed);
                let standing: BTreeSet<String> = (meant.into_iter())
                    .filter(|(row, _)| !position.has_read(row))
                    .map(|(row, _)| place_tag(place.clone(), row.thread))
                    .collect();
                for place in standing {
                    reader.host.notify::<NotifySeen>(place);
                }
            },
            cx,
        );
    }

    fn save_announced(&mut self) {
        let Some(Some(announced)) = &self.announced else {
            return;
        };
        if !self.unsaved {
            return;
        }
        let mut kept = announced.clone();
        kept.extend(
            self.reading
                .iter()
                .map(|(room, from)| (room.clone(), *from)),
        );
        self.unsaved = false;
        if self.saved.as_ref() != Some(&kept) {
            store::set(&self.host, &notified_key(&self.session.signer), Some(&kept));
            self.saved = Some(kept);
        }
    }

    #[cfg(test)]
    fn meant(&self) -> i64 {
        (self.rooms.as_deref().into_iter().flatten())
            .filter_map(|info| self.counted.get(&info.channel.id))
            .map(|count| count.meant)
            .sum()
    }

    fn settle_badge(&mut self, _: &mut Context<Self>) {
        if self.badge != Some(0) {
            self.badge = Some(0);
            self.host.notify::<HostBadge>(0);
        }
    }
}

fn moved_places(
    held: &BTreeMap<String, conversations::ReadPosition>,
    next: &BTreeMap<String, conversations::ReadPosition>,
) -> Vec<String> {
    held.keys()
        .chain(next.keys())
        .filter(|room| held.get(*room) != next.get(*room))
        .cloned()
        .collect()
}

fn archived_since(was: Option<&Vec<ChannelInfo>>, now: &[ChannelInfo]) -> Vec<(String, u64)> {
    let Some(was) = was else {
        return Vec::new();
    };
    let open: BTreeSet<&str> = (was.iter())
        .filter(|info| !info.channel.archived)
        .map(|info| info.channel.id.as_str())
        .collect();
    (now.iter())
        .filter(|info| info.channel.archived && open.contains(info.channel.id.as_str()))
        .map(|info| (info.channel.id.clone(), info.head_seq))
        .collect()
}

async fn unread_rows(
    host: Host,
    channel_id: String,
    (from, head): (u64, u64),
    me: u64,
) -> Result<(Vec<MsgRow>, Followed), Error> {
    let rows = host
        .query(conversations::ask::MessagesAroundAt {
            at: crate::place::address(&channel_id),
            seq: head,
            viewer: Principal::writer(Some(me)).into_iter().collect(),
            page: PageRequest {
                after: None,
                limit: Some((head - from).saturating_mul(2)),
            },
        })
        .await?;
    let roots: BTreeSet<u64> = rows
        .iter()
        .filter(|row| row.seq > from && row.seq <= head)
        .filter_map(|row| row.thread)
        .collect();
    let followed = host
        .query(conversations::ask::Followed {
            resource: crate::place::resource(&channel_id),
            account: me,
            roots: roots.into_iter().collect(),
        })
        .await?;
    Ok((rows, followed))
}

pub(crate) fn place_tag(tag: String, root: Option<u64>) -> String {
    match root {
        Some(root) => format!("{tag}/thread/{root}"),
        None => tag,
    }
}

fn place_on_screen(screen: &BTreeSet<String>, row: &MsgRow) -> bool {
    screen
        .iter()
        .filter_map(|route| links::route_target(route))
        .any(|(room, seq)| {
            room == crate::message::room_id(row) && row.thread == (seq != 0).then_some(seq)
        })
}

fn notification_reason(
    row: &MsgRow,
    me: u64,
    followed: &Followed,
    choice: Choice,
    reader_in_app: bool,
) -> Option<Why> {
    let (listening, cut) = choice.listening_and_cut();
    conversations::notice::why(row, me, followed, listening, cut, reader_in_app)
}

fn tell_unopened(host: &Host, posting: Posting, notice: Notification, item: &str, title: String) {
    if posting.sealed {
        let item = item.to_owned();
        host.notify::<NotifySealed>(NoticeAbout {
            notice,
            item,
            title,
        });
    } else {
        tell(host, posting.about, notice, item, title);
    }
}

fn tell(host: &Host, about: bool, notice: Notification, item: &str, title: String) {
    if about {
        let item = item.to_owned();
        host.notify::<NotifyPostAbout>(NoticeAbout {
            notice,
            item,
            title,
        });
    } else {
        host.notify::<NotifyPost>(notice);
    }
}

fn notice(row: &MsgRow, why: Why, me: u64, name: &str, chain: &str, names: &Names) -> Notification {
    let sender = names.author(&row.author);
    let tag = place_tag(
        tag(me, &crate::message::room_id(row), name, names),
        row.thread,
    );
    Notification {
        title: match why {
            Why::Direct => sender,
            Why::Mention => format!("{sender} mentioned you"),
            Why::RoomMention(mention) => format!("{sender} mentioned @{}", mention.word()),
            Why::Thread => format!("{sender} replied in a thread"),
            Why::Room => format!("{sender} in {tag}"),
            Why::Notice => format!("{sender} sent you a notice"),
        },
        body: message_body(&row.blocks, names),
        tag,
        link: links::channel_link(chain, &crate::message::room_id(row), Some(row.seq))
            .unwrap_or_default(),
        ..Notification::default()
    }
}

pub(crate) fn tag(me: u64, room: &str, name: &str, names: &Names) -> String {
    match direct_peer_of(names, me, room) {
        Some(peer) => format!("@{}", names.author(&peer)),
        None => format!("#{name}"),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Choice {
    All,
    #[default]
    Mentions,
    Off,
}

impl Choice {
    pub(crate) fn listening_and_cut(self) -> (bool, Option<Notices>) {
        match self {
            Choice::All => (true, None),
            Choice::Mentions => (false, Some(Notices::Mentions)),
            Choice::Off => (false, Some(Notices::Off)),
        }
    }

    pub(crate) fn op(self, channel_id: String) -> conversations::Op {
        match self.listening_and_cut() {
            (true, _) => conversations::Op::Listen {
                resource: crate::place::resource(&channel_id),
                listening: true,
            },
            (false, notices) => conversations::Op::SetNotices {
                resource: crate::place::resource(&channel_id),
                notices,
            },
        }
    }

    pub(crate) fn op_for(self, accounts: Vec<u64>, channel_id: String) -> conversations::Op {
        let (listening, notices) = self.listening_and_cut();
        conversations::Op::ChooseForMany {
            accounts,
            resource: crate::place::resource(&channel_id),
            listening,
            notices,
        }
    }

    pub(crate) fn of(listening: bool, notices: Option<Notices>) -> Choice {
        match (listening, notices) {
            (true, _) => Choice::All,
            (false, Some(Notices::Off)) => Choice::Off,
            (false, Some(Notices::Mentions) | None) => Choice::Mentions,
        }
    }
}

pub(crate) async fn choices(host: Host, me: u64) -> Result<BTreeMap<String, Choice>, Error> {
    let page = |after| PageRequest {
        after,
        ..PageRequest::every()
    };
    let every = host
        .query_all(|after| conversations::ask::Listening {
            account: me,
            page: page(after),
        })
        .await?;
    let cut = host
        .query_all(|after| conversations::ask::Notices {
            account: me,
            page: page(after),
        })
        .await?;
    let room = |resource: &conversations::Resource| chat::room_of(&resource.key());
    let every = (every.iter()).filter_map(|resource| Some((room(resource)?, Choice::All)));
    let cut = (cut.iter()).filter_map(|(resource, notices)| {
        Some((room(resource)?, Choice::of(false, Some(*notices))))
    });
    Ok(every.chain(cut).collect())
}

pub(crate) fn choices_moved(heard: Heard<'_>, me: u64) -> bool {
    let mine = [
        conversations::tables::LISTENING.key(&me),
        conversations::tables::NOTICES.key(&me),
    ];
    heard.whole()
        || (heard.talk_keys().iter()).any(|key| mine.iter().any(|head| key.starts_with(head)))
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
    Rooms(Vec<(String, Option<ChannelInfo>)>, BTreeMap<String, u64>),
}

impl Moved {
    pub(crate) fn heard(&mut self, heard: Heard<'_>) {
        match heard {
            Heard::Whole => self.every = true,
            heard => {
                self.rooms
                    .extend(chat::view::channels_written(heard.chat_keys()));
                let heads = conversations::view::heads_written(heard.talk_keys());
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
) -> Result<BTreeMap<String, u64>, Error> {
    let resources: Vec<_> = rooms
        .into_iter()
        .map(|room| crate::place::resource(room))
        .collect();
    if resources.is_empty() {
        return Ok(BTreeMap::new());
    }
    Ok((host.query(conversations::ask::Heads { resources }).await?)
        .into_iter()
        .filter_map(|(room, head)| Some((chat::room_of(&room.key())?, head)))
        .collect())
}

pub(crate) async fn listed(
    host: &Host,
    rooms: Vec<::chat::ChannelInfo>,
) -> Result<Vec<ChannelInfo>, Error> {
    let heads = heads_of(host, rooms.iter().map(|info| &info.channel.id)).await?;
    Ok((rooms.into_iter())
        .map(|info| {
            let head = heads.get(&info.channel.id).copied().unwrap_or(0);
            ChannelInfo::of(info, head)
        })
        .collect())
}

pub(crate) fn landed(held: Option<Vec<ChannelInfo>>, read: ListRead) -> Vec<ChannelInfo> {
    let (rooms, heads) = match read {
        ListRead::Every(every) => return every,
        ListRead::Rooms(rooms, heads) => (rooms, heads),
    };
    let mut list = held.unwrap_or_default();
    for (room, head) in heads {
        if let Some(held) = list.iter_mut().find(|held| held.channel.id == room) {
            held.head_seq = head;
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
