//! Chat's notifier: the notices it hands the host's centre (`chat::notice::why` says what is meant
//! for the reader, `asks.rs` the asks waiting on them and the badge), and what it announced, kept
//! under `notified/<signer>` so a run posts what came while none ran, once (README, "The notifier").
use std::collections::{BTreeMap, BTreeSet};

use chat::notice::Why;
use chat::view::Names;
use chat::{ChannelInfo, Followed, MsgRow, Notices, PageRequest, Principal};
use identity::Identity;
use view::prelude::*;
use view::{Notifier, store};

use crate::links;
use crate::message::message_body;
use crate::names::direct_peer_of;

pub(crate) fn reads_key(signer: &str) -> String {
    format!("reads/{signer}")
}

fn notified_key(signer: &str) -> String {
    format!("notified/{signer}")
}

fn since_key(signer: &str) -> String {
    format!("unread-since/{signer}")
}

/// Chat's notifier: what it knows of the reader and the rooms, and what it
/// has counted and announced.
#[derive(Default)]
pub struct ChatNotices {
    session: Session,
    run: u64,
    names: Option<Names>,
    reading_names: bool,
    names_again: bool,
    rooms: Option<Vec<ChannelInfo>>,
    moved: Moved,
    reading_rooms: bool,
    reads: Option<BTreeMap<String, u64>>,
    places: Option<BTreeMap<String, chat::ReadPosition>>,
    announced: Option<Option<BTreeMap<String, u64>>>,
    saved: Option<BTreeMap<String, u64>>,
    since: Option<BTreeMap<String, u64>>,
    choices: Option<BTreeMap<String, Choice>>,
    counted: BTreeMap<String, Count>,
    reading: BTreeMap<String, u64>,
    counting: BTreeSet<String>,
    unsure: BTreeSet<String>,
    unreadable: BTreeSet<String>,
    screen: BTreeSet<String>,
    badge: Option<i64>,
    whole: bool,
    dirty: BTreeSet<String>,
    unsaved: bool,
    asked: asks::Asked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Count {
    cursor: u64,
    to: u64,
    meant: i64,
    position: chat::ReadPosition,
}

impl Notifier for ChatNotices {
    const NAME: &'static str = "Chat";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Notify,
        Capability::Store,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |notices, session, cx| match session {
            Ok(session) => notices.session_changed(session, cx),
            Err(refusal) => log_refused(cx, "the session", &refusal),
        })
        .detach();
        cx.follow::<Changes<chat::Chat>>((), |notices, change, cx| match change {
            Ok(change) => {
                let change = change.as_ref();
                notices.moved.heard(change);
                notices.load_rooms(cx);
                notices.load_asks(cx);
                let foreigners = chat::ask::Foreigners {
                    page: PageRequest::every(),
                };
                let met_another_network =
                    change.is_some_and(|change| change.touches::<chat::Chat, _>(&foreigners));
                let read_names = notices.names.is_none() || met_another_network;
                if read_names {
                    notices.load_names(cx);
                }
                if let Some(me) = notices.session.account
                    && change.is_none_or(|change| choices_moved(change, me))
                {
                    notices.load_choices(cx);
                }
            }
            Err(refusal) => log_refused(cx, "chat's live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<Identity>>((), |notices, head, cx| match head {
            Ok(_) => notices.load_names(cx),
            Err(refusal) => log_refused(cx, "identity's live heads", &refusal),
        })
        .detach();
        cx.follow::<StoreChanges>((), |notices, key, cx| match key {
            Ok(key) if key == crate::read::key(&notices.session.signer) => notices.load_places(cx),
            Ok(_) => {}
            Err(refusal) => log_refused(cx, "the store's changes", &refusal),
        })
        .detach();
        cx.follow::<HostScreen>((), |notices, routes, cx| match routes {
            Ok(routes) => notices.screen_changed(routes, cx),
            Err(refusal) => log_refused(cx, "the screen", &refusal),
        })
        .detach();
        Self::default()
    }
}

fn log_refused(cx: &mut Context<ChatNotices>, what: &str, refusal: &Error) {
    cx.host()
        .log(format!("{}: {what} refused: {refusal}", ChatNotices::NAME));
}

impl ChatNotices {
    fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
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
            session: next,
            run: self.run + 1,
            screen: std::mem::take(&mut self.screen),
            badge: self.badge,
            whole: true,
            ..Self::default()
        };
        if !self.session.connected || self.session.signer.is_empty() {
            return self.settle_badge(cx);
        }
        self.load_names(cx);
        self.load_places(cx);
        self.load_announced(cx);
        self.load_since(cx);
        self.load_choices(cx);
        self.load_rooms(cx);
        self.load_asked(cx);
        self.load_asks(cx);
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
        if self.reading_names {
            self.names_again = true;
            return;
        }
        self.reading_names = true;
        let (host, foreigners) = (cx.host(), cx.host());
        let names =
            ::chat::view::roster(move |ask| host.query(ask), move |ask| foreigners.query(ask));
        self.load(
            names,
            |notices, names, cx| {
                notices.reading_names = false;
                match names {
                    Ok(names) => {
                        notices.whole |= notices.names.is_none();
                        notices.names = Some(names);
                        notices.settle(cx);
                    }
                    Err(refusal) => log_refused(cx, "the names", &refusal),
                }
                if std::mem::take(&mut notices.names_again) {
                    notices.load_names(cx);
                }
            },
            cx,
        );
    }

    fn load_places(&mut self, cx: &mut Context<Self>) {
        let asked = crate::read::load_positions(cx.host(), self.session.signer.clone());
        self.load(
            asked,
            |notices, loaded, cx| {
                match loaded {
                    Ok((places, _)) => {
                        match &notices.places {
                            Some(held) => notices.dirty.extend(moved_places(held, &places)),
                            None => notices.whole = true,
                        }
                        notices.reads = Some(
                            places
                                .iter()
                                .map(|(room, position)| (room.clone(), position.timeline))
                                .collect(),
                        );
                        notices.places = Some(places);
                    }
                    Err(refusal) => log_refused(cx, "the read positions", &refusal),
                }
                notices.settle(cx);
            },
            cx,
        );
    }

    fn load_announced(&mut self, cx: &mut Context<Self>) {
        let kept =
            store::get::<BTreeMap<String, u64>>(&cx.host(), &notified_key(&self.session.signer));
        self.load(
            kept,
            |notices, kept, cx| {
                let kept = kept.unwrap_or_else(|refusal| {
                    log_refused(cx, "what was announced", &refusal);
                    None
                });
                notices.saved = kept.clone();
                notices.announced = Some(kept);
                notices.whole = true;
                notices.settle(cx);
            },
            cx,
        );
    }

    fn load_since(&mut self, cx: &mut Context<Self>) {
        let since =
            store::get::<BTreeMap<String, u64>>(&cx.host(), &since_key(&self.session.signer));
        self.load(
            since,
            |notices, since, cx| {
                let since = since.unwrap_or_else(|refusal| {
                    log_refused(cx, "where the badge counts from", &refusal);
                    None
                });
                notices.since = Some(since.unwrap_or_default());
                notices.whole = true;
                notices.settle(cx);
            },
            cx,
        );
    }

    fn load_choices(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.session.account else {
            return;
        };
        self.load(
            choices(cx.host(), me),
            |notices, choices, cx| {
                let choices = choices.unwrap_or_else(|refusal| {
                    log_refused(cx, "the reader's choices", &refusal);
                    BTreeMap::new()
                });
                notices.whole |= notices.choices.is_none();
                let was = notices.choices.take().unwrap_or_default();
                for room in was.keys().chain(choices.keys()) {
                    if was.get(room) == choices.get(room) {
                        continue;
                    }
                    notices.dirty.insert(room.clone());
                    if let Some(count) = notices.counted.get_mut(room) {
                        *count = Count {
                            to: count.cursor,
                            meant: 0,
                            ..count.clone()
                        };
                    }
                }
                notices.choices = Some(choices);
                notices.settle(cx);
            },
            cx,
        );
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
                        match &read {
                            ListRead::Every(_) => notices.whole = true,
                            ListRead::Rooms(rooms) => notices
                                .dirty
                                .extend(rooms.iter().map(|(room, _)| room.clone())),
                        }
                        notices.rooms = Some(landed(notices.rooms.take(), read));
                        notices.settle(cx);
                        notices.load_rooms(cx);
                    }
                    Err(refusal) => {
                        notices.moved.put_back(moved);
                        log_refused(cx, "the rooms", &refusal);
                    }
                }
            },
            cx,
        );
    }

    fn screen_changed(&mut self, routes: Vec<String>, cx: &mut Context<Self>) {
        self.screen = routes.into_iter().collect();
        self.whole = true;
        self.settle(cx);
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        self.settle_asks(cx);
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
        for info in rooms {
            if !whole && !dirty.contains(&info.channel.id) {
                continue;
            }
            let (room, head) = (info.channel.id.clone(), info.head_seq);
            seen.insert(room.clone());
            let kept = reads.get(&room).copied();
            let was = match announced.get(&room) {
                Some(&was) => was,
                None => {
                    let was = if first { head } else { 0 };
                    announced.insert(room.clone(), was);
                    self.unsaved = true;
                    was
                }
            };
            let start = match kept {
                Some(cursor) => {
                    since_moved |= since.remove(&room).is_some();
                    cursor
                }
                None => match since.get(&room) {
                    Some(&start) => start,
                    None => {
                        since.insert(room.clone(), was);
                        since_moved = true;
                        was
                    }
                },
            };
            let mut position = places
                .get(&room)
                .cloned()
                .unwrap_or_else(|| chat::ReadPosition::at(start));
            if let Some(previous) = self.counted.get(&room) {
                position.advance(None, previous.position.timeline);
                for (&root, &cursor) in &previous.position.threads {
                    position.advance(Some(root), cursor);
                }
            }
            for route in &self.screen {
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
            store::set(&cx.host(), &since_key(&self.session.signer), Some(&*since));
        }
        if !uncounted.is_empty() {
            self.count(uncounted, me, cx);
        }
        for (room, news, head) in due {
            self.read(room, news, head, me, cx);
        }
        self.save_announced(cx);
        self.settle_badge(cx);
    }

    fn count(&mut self, rooms: Vec<(String, chat::ReadPosition)>, me: u64, cx: &mut Context<Self>) {
        self.counting
            .extend(rooms.iter().map(|(room, _)| room.clone()));
        let asked = cx.host().query(chat::ask::ReadCounts {
            account: me,
            rooms: rooms.clone(),
        });
        self.load(
            asked,
            move |notices, result, cx| {
                for (room, _) in &rooms {
                    notices.counting.remove(room);
                    notices.dirty.insert(room.clone());
                }
                match result {
                    Ok(counts) => {
                        for (room, _) in &rooms {
                            let answered = counts.iter().any(|count| &count.channel_id == room);
                            if !answered {
                                notices.unreadable.insert(room.clone());
                            }
                        }
                        for counted in counts {
                            let Some((_, position)) =
                                rooms.iter().find(|(room, _)| room == &counted.channel_id)
                            else {
                                continue;
                            };
                            if let Some(count) = notices.counted.get_mut(&counted.channel_id) {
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
                        notices
                            .unsure
                            .extend(rooms.iter().map(|(room, _)| room.clone()));
                    }
                }
                notices.settle(cx);
            },
            cx,
        );
    }

    fn read(&mut self, room: String, from: u64, head: u64, me: u64, cx: &mut Context<Self>) {
        let fresh = head - from;
        let host = cx.host();
        let channel_id = room.clone();
        let asked = async move {
            let rows = host
                .query(chat::ask::MessagesAround {
                    channel_id: channel_id.clone(),
                    seq: head,
                    viewer: Principal::writer(Some(me)).into_iter().collect(),
                    page: PageRequest {
                        after: None,
                        limit: Some(fresh.saturating_mul(2)),
                    },
                })
                .await?;
            let roots: BTreeSet<u64> = rows
                .iter()
                .filter(|row| row.seq > from && row.seq <= head)
                .filter_map(|row| row.thread)
                .collect();
            let followed = host
                .query(chat::ask::Followed {
                    channel_id,
                    account: me,
                    roots: roots.into_iter().collect(),
                })
                .await?;
            Ok((rows, followed))
        };
        self.reading.insert(room.clone(), from);
        self.unsaved = true;
        self.load(
            asked,
            move |notices, read, cx| {
                notices.reading.remove(&room);
                notices.unsaved = true;
                notices.dirty.insert(room.clone());
                let (rows, followed) = match read {
                    Ok(read) => read,
                    Err(refusal) => {
                        log_refused(cx, "the new messages", &refusal);
                        if let Some(Some(announced)) = &mut notices.announced {
                            announced.insert(room.clone(), from);
                        }
                        return;
                    }
                };
                let choice = notices
                    .choices
                    .iter()
                    .flatten()
                    .find_map(|(chosen, choice)| (*chosen == room).then_some(*choice))
                    .unwrap_or_default();
                let empty = Names::default();
                let names = notices.names.as_ref().unwrap_or(&empty);
                let name = notices
                    .rooms
                    .iter()
                    .flatten()
                    .find(|info| info.channel.id == room)
                    .map(|info| info.channel.name.clone())
                    .unwrap_or_default();
                let meant: Vec<(&MsgRow, Why)> = rows
                    .iter()
                    .filter(|row| row.seq > from && row.seq <= head)
                    .filter(|row| !asks::asks_me(row, me))
                    .filter_map(|row| Some((row, notification_reason(row, me, &followed, choice)?)))
                    .collect();
                let position = notices
                    .counted
                    .get(&room)
                    .map(|count| count.position.clone())
                    .unwrap_or_else(|| chat::ReadPosition::at(from));
                for (row, why) in meant {
                    let read = position.has_read(row) || place_on_screen(&notices.screen, row);
                    if read {
                        continue;
                    }
                    let post = notice(row, why, me, &name, &notices.session.chain_id, names);
                    cx.host().notify::<NotifyPost>(post);
                }
                notices.settle(cx);
            },
            cx,
        );
    }

    fn save_announced(&mut self, cx: &mut Context<Self>) {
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
            store::set(&cx.host(), &notified_key(&self.session.signer), Some(&kept));
            self.saved = Some(kept);
        }
    }

    #[cfg(test)]
    fn meant(&self) -> i64 {
        (self.rooms.iter().flatten())
            .filter_map(|info| self.counted.get(&info.channel.id))
            .map(|count| count.meant)
            .sum()
    }

    fn settle_badge(&mut self, cx: &mut Context<Self>) {
        let signed_in = self.session.connected && self.session.account.is_some();
        let count = match (self.asked.waiting, signed_in) {
            (Some(waiting), true) => waiting,
            (_, false) => 0,
            (None, true) => return,
        };
        if self.badge != Some(count) {
            self.badge = Some(count);
            cx.host().notify::<HostBadge>(count);
        }
    }
}

fn moved_places(
    held: &BTreeMap<String, chat::ReadPosition>,
    next: &BTreeMap<String, chat::ReadPosition>,
) -> Vec<String> {
    held.keys()
        .chain(next.keys())
        .filter(|room| held.get(*room) != next.get(*room))
        .cloned()
        .collect()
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
        .any(|(room, seq)| room == row.channel_id && row.thread == (seq != 0).then_some(seq))
}

fn notification_reason(row: &MsgRow, me: u64, followed: &Followed, choice: Choice) -> Option<Why> {
    let (listening, cut) = match choice {
        Choice::Every => (true, None),
        Choice::Default => (false, None),
        Choice::Cut(notices) => (false, Some(notices)),
    };
    chat::notice::why(row, me, followed, listening, cut)
}

fn notice(row: &MsgRow, why: Why, me: u64, name: &str, chain: &str, names: &Names) -> Notification {
    let sender = names.author(&row.author);
    let tag = place_tag(tag(me, &row.channel_id, name, names), row.thread);
    Notification {
        title: match why {
            Why::Direct => sender,
            Why::Mention => format!("{sender} mentioned you"),
            Why::Thread => format!("{sender} replied in a thread"),
            Why::Room => format!("{sender} in {tag}"),
            Why::Notice => format!("{sender} sent you a notice"),
        },
        body: message_body(&row.blocks, names),
        tag,
        link: links::channel_link(chain, &row.channel_id, Some(row.seq)).unwrap_or_default(),
        ..Notification::default()
    }
}

pub(crate) fn tag(me: u64, room: &str, name: &str, names: &Names) -> String {
    match direct_peer_of(me, room) {
        Some(peer) => format!("@{}", names.author(&peer)),
        None => format!("#{name}"),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Choice {
    Every,
    #[default]
    Default,
    Cut(Notices),
}

impl Choice {
    pub(crate) fn op(self, channel_id: String) -> chat::Op {
        match self {
            Choice::Every => chat::Op::Listen {
                channel_id,
                listening: true,
            },
            Choice::Default => chat::Op::SetNotices {
                channel_id,
                notices: None,
            },
            Choice::Cut(notices) => chat::Op::SetNotices {
                channel_id,
                notices: Some(notices),
            },
        }
    }

    pub(crate) fn op_for(self, accounts: Vec<u64>, channel_id: String) -> chat::Op {
        let (listening, notices) = match self {
            Choice::Every => (true, None),
            Choice::Default => (false, None),
            Choice::Cut(notices) => (false, Some(notices)),
        };
        chat::Op::ChooseForMany {
            accounts,
            channel_id,
            listening,
            notices,
        }
    }

    pub(crate) fn of(listening: bool, notices: Option<Notices>) -> Choice {
        match (listening, notices) {
            (true, _) => Choice::Every,
            (false, None) => Choice::Default,
            (false, Some(notices)) => Choice::Cut(notices),
        }
    }
}

pub(crate) async fn choices(host: Host, me: u64) -> Result<BTreeMap<String, Choice>, Error> {
    let page = |after| PageRequest {
        after,
        ..PageRequest::every()
    };
    let every = host
        .query_all(|after| chat::ask::Listening {
            account: me,
            page: page(after),
        })
        .await?;
    let cut = host
        .query_all(|after| chat::ask::Notices {
            account: me,
            page: page(after),
        })
        .await?;
    let every = every.into_iter().map(|room| (room, Choice::Every));
    let cut = cut
        .into_iter()
        .map(|(room, notices)| (room, Choice::Cut(notices)));
    Ok(every.chain(cut).collect())
}

pub(crate) fn choices_moved(change: &Change, me: u64) -> bool {
    let mine = [
        chat::tables::LISTENING.key(&me),
        chat::tables::NOTICES.key(&me),
    ];
    change
        .keys
        .iter()
        .any(|key| mine.iter().any(|head| key.starts_with(head)))
}

mod asks;
#[cfg(test)]
mod tests;

#[derive(Clone, Default)]
pub(crate) struct Moved {
    every: bool,
    rooms: BTreeSet<String>,
}

pub(crate) enum ListRead {
    Every(Vec<ChannelInfo>),
    Rooms(Vec<(String, Option<ChannelInfo>)>),
}

impl Moved {
    pub(crate) fn heard(&mut self, change: Option<&view::methods::Change>) {
        match change {
            Some(change) => self
                .rooms
                .extend(chat::view::channels_written(&change.keys)),
            None => self.every = true,
        }
    }

    pub(crate) fn every(&mut self) {
        self.every = true;
    }

    pub(crate) fn take(&mut self, held: bool) -> Option<Moved> {
        let moved = std::mem::take(self);
        let every = moved.every || !held;
        (every || !moved.rooms.is_empty()).then_some(Moved {
            every,
            rooms: moved.rooms,
        })
    }

    pub(crate) fn put_back(&mut self, moved: Moved) {
        self.every |= moved.every;
        self.rooms.extend(moved.rooms);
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
        return Ok(ListRead::Every(every));
    }
    let mut rooms = Vec::new();
    for room in moved.rooms {
        let asked = chat::ask::Channel {
            channel_id: room.clone(),
        };
        let info = host.query(asked).await?;
        rooms.push((room, info));
    }
    Ok(ListRead::Rooms(rooms))
}

pub(crate) fn landed(held: Option<Vec<ChannelInfo>>, read: ListRead) -> Vec<ChannelInfo> {
    let rooms = match read {
        ListRead::Every(every) => return every,
        ListRead::Rooms(rooms) => rooms,
    };
    let mut list = held.unwrap_or_default();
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
