//! The composer's events for one target, run through its draft: the
//! sends it makes, and which drafts are kept.
use crate::composer::{Draft, Event, HeldSend, MentionChoice, Outcome, Send, Target, pending_row};
use crate::names::mention_token;
use crate::{Chat, Mode, words};
use conversations::MsgRow;
use conversations::message::Attachment;
use futures::StreamExt;
use std::cmp::Reverse;
use view::Host;
use view::prelude::*;

const JOB_FOLDERS: [&str; 2] = ["jobs", "draft"];

fn room_mention_choices() -> impl Iterator<Item = MentionChoice> {
    conversations::RoomMention::EVERY
        .into_iter()
        .map(|mention| MentionChoice {
            token: format!("@{}", mention.word()),
            label: mention.word().to_owned(),
            hint: Some(whom_it_calls(mention).to_owned()),
            picture: None,
            offered: true,
            sigil: '@',
            typed: false,
            group: None,
        })
}

fn whom_it_calls(mention: conversations::RoomMention) -> &'static str {
    match mention {
        conversations::RoomMention::Channel | conversations::RoomMention::All => {
            "everyone in the room"
        }
        conversations::RoomMention::Here => "everyone in the room who is in the app",
        conversations::RoomMention::Agents => "every agent in the room",
    }
}

impl Chat {
    // Every name a mention may carry, each marked whether the menu offers
    // it: after `@` the roster's and the room's members', after `#` the rooms.
    pub(crate) fn mention_choices(&self) -> Vec<MentionChoice> {
        let mut choices = self.custom.choices("", self.skin_tone);
        if self.names.ready().is_some() {
            choices.extend(self.people_choices());
            choices.extend(self.room_choices());
        }
        choices
    }

    // What the menu a name typed after `sigil` opens offers: the rooms after `#`, the people
    // after `@`, the emoji `typed` names after `:`.
    pub(crate) fn naming_choices(&self, sigil: char, typed: &str) -> Vec<MentionChoice> {
        match (self.names.ready(), sigil) {
            (_, ':') => self.custom.choices(typed, self.skin_tone),
            (None, _) => Vec::new(),
            (Some(_), '#') => self.room_choices(),
            (Some(_), _) => self.people_choices(),
        }
    }

    fn people_choices(&self) -> Vec<MentionChoice> {
        let Some(names) = self.names.ready() else {
            return Vec::new();
        };
        let members: Vec<_> = self
            .roster()
            .into_iter()
            .map(|(principal, _)| principal)
            .collect();
        let people = crate::names::mention_choices(names, &members)
            .into_iter()
            .map(|choice| MentionChoice {
                token: mention_token(&choice.principal),
                hint: self
                    .unanswered(&choice.principal)
                    .map(|why| format!("Answers {why}")),
                picture: None,
                label: choice.label,
                offered: choice.offered,
                sigil: '@',
                typed: false,
                group: None,
            });
        room_mention_choices().chain(people).collect()
    }

    fn room_choices(&self) -> Vec<MentionChoice> {
        let Some(link) = crate::links::channel_links(&self.session.chain_id) else {
            return Vec::new();
        };
        let mut rooms: Vec<(bool, Option<u64>, MentionChoice)> = self
            .channels
            .ready()
            .into_iter()
            .flatten()
            .filter(|info| !::chat::is_direct(&info.channel.id))
            .filter_map(|info| {
                let link = link(&info.channel.id)?;
                let name = &info.channel.name;
                let label: String = name
                    .chars()
                    .filter(|c| !matches!(c, '[' | ']' | '\n' | '\r'))
                    .collect();
                let made_by_people = ::chat::namespace::program(&info.channel.id).is_none();
                let job = matches!(
                    crate::room_list::segments(name).as_slice(),
                    [folder, _] if JOB_FOLDERS.contains(folder)
                );
                let group = match job {
                    true => "Jobs",
                    false => "Channels",
                };
                let room = MentionChoice {
                    token: format!("[#{label}]({link})"),
                    label: name.clone(),
                    hint: None,
                    picture: None,
                    offered: made_by_people && !info.channel.archived,
                    sigil: '#',
                    typed: true,
                    group: Some(group.to_owned()),
                };
                Some((job, self.active.get(&info.channel.id).copied(), room))
            })
            .collect();
        rooms.sort_by_cached_key(|(job, active, room)| {
            (*job, Reverse(*active), room.label.to_lowercase())
        });
        rooms.into_iter().map(|(_, _, room)| room).collect()
    }

    pub(crate) fn composer(
        &mut self,
        target: Target,
        event: Event,
        window: &mut view::Window,
        cx: &mut Context<Self>,
    ) {
        let key = target.key();
        let held = self.composer_inputs(&key);
        self.composer_event(target, event, window, cx);
        if self.composer_inputs(&key) != held {
            self.settle(crate::settle::Moved::DRAFTS, cx);
        }
    }

    fn composer_inputs(&self, key: &str) -> (Option<bool>, Option<Option<String>>, Option<String>) {
        let quote = self.drafts.get(key).map(|draft| draft.quote.clone());
        let words = self.typing.words.get(key).copied();
        (words, quote, self.editing().map(|target| target.key()))
    }

    fn composer_event(
        &mut self,
        target: Target,
        event: Event,
        window: &mut view::Window,
        cx: &mut Context<Self>,
    ) {
        let key = target.key();
        let naming = (self.drafts.get(&key)).and_then(|draft| draft.typed());
        let choices = match (&event, naming) {
            (Event::Action(_), Some((':', typed))) => self.naming_choices(':', &typed),
            (Event::Action(_), _) => self.mention_choices(),
            (Event::Key(..), Some((sigil, typed))) => self.naming_choices(sigil, &typed),
            _ => Vec::new(),
        };
        // the draft the frame drew; none is an event that came the tick
        // after its composer left the screen
        let Some(draft) = self.drafts.get_mut(&key) else {
            return;
        };
        if let Event::Dropped(files) = event {
            cx.notify();
            return self.attach(&target, files, cx);
        }
        let changed = matches!(event, Event::Changed(_));
        let outcome = draft.handle(event, &key, &choices, window);
        if outcome != Outcome::Unchanged {
            draft.drawn_as = Some(draft.drawn());
            cx.notify();
        }
        let words = !draft.body().is_empty();
        if let Target::Post { channel, thread } = &target {
            let had = self
                .typing
                .words
                .insert(key.clone(), words)
                .unwrap_or(words);
            let began = changed && words && !had;
            if began {
                self.typing.began = Some((channel.clone(), *thread));
            }
        }
        let Outcome::Action(tag) = outcome else {
            return;
        };
        match tag.as_str() {
            "send" => {
                if let Some(send) = draft.submitted.take() {
                    self.post_draft(target, send, cx);
                }
            }
            "attach" => self.pick_files(target, cx),
            "paste" => self.paste(target, cx),
            tag => {
                let removed = tag.strip_prefix("remove:").and_then(|id| id.parse().ok());
                if let Some(id) = removed {
                    self.remove_file(&target, id, cx);
                }
            }
        }
    }

    /// Makes the drafts agree with the screen, whenever the place or a draft moves: each
    /// composer the frame draws has its stored draft, whatever wrote the
    /// room, the thread or the menu, so the draft a frame lowers is the one
    /// that hears what is typed into it. (An edit's is seeded with its
    /// message where its menu opens.) A draft whose composer is off screen
    /// stays while it holds something: the map is saved whole, and must
    /// not grow with every room opened or every edit begun.
    pub(crate) fn seat_drafts(&mut self, cx: &mut Context<Self>) {
        let mut shown = Vec::new();
        if let Some(room) = &self.room {
            let post = |thread| {
                let channel = room.id.clone();
                Target::Post { channel, thread }.key()
            };
            shown.push(post(None));
            shown.extend(room.threads.keys().map(|root| post(Some(*root))));
        }
        shown.extend(self.editing().map(|target| target.key()));
        self.drafts
            .retain(|key, draft| shown.contains(key) || !spent(key, draft));
        for key in shown {
            let draft = self.drafts.entry(key).or_default();
            draft.drawn_as = Some(draft.drawn());
            draft.box_focus.get_or_insert_with(|| cx.focus_handle());
        }
    }

    /// The message the open menu edits, as its composer's target.
    pub(crate) fn editing(&self) -> Option<Target> {
        let menu = self.menu.as_ref().filter(|m| m.mode == Mode::Editing)?;
        Some(Target::Edit {
            channel: self.room_id(),
            seq: menu.seq,
            base_rev: menu.rev,
        })
    }

    pub(crate) fn post_draft(&mut self, target: Target, send: Send, cx: &mut Context<Self>) {
        if let Some(pending) = self.invite_ask.take() {
            self.post_now(pending.target, pending.send, cx);
        }
        let missing = self.unseated_mentions(&target, &send.body);
        if !missing.is_empty() {
            self.invite_ask = Some(crate::InviteAsk {
                target,
                send,
                missing,
            });
            cx.notify();
            return;
        }
        self.post_now(target, send, cx);
    }

    pub(crate) fn post_now(&mut self, target: Target, send: Send, cx: &mut Context<Self>) {
        let key = target.key();
        let me = self.me();
        let Some(draft) = self.drafts.get_mut(&key) else {
            return;
        };
        if draft.uploading() {
            let waiting = draft.wait(send, target.clone());
            let row = me.and_then(|me| crate::composer::waiting_row(waiting, me));
            if let Some(row) = row {
                self.hold(&target, row, cx);
            }
            return;
        }
        let (files, message) = draft.take_files(&target);
        draft.in_flight.push(send.clone());
        self.send(key, send, files, message, target, cx);
    }

    pub(crate) fn send(
        &mut self,
        key: String,
        send: Send,
        files: Vec<Attachment>,
        message: Option<String>,
        target: Target,
        cx: &mut Context<Self>,
    ) {
        let me = self.me();
        let route = self.route(&target, cx);
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let filed = message.clone();
            let minted = async {
                let id = match filed {
                    Some(id) => id,
                    None => host.ask::<HostId>("message".into()).await?,
                };
                crate::composer::op(id.clone(), &send, &files, &target).map(|op| (id, op))
            }
            .await;
            let minted_id = minted.as_ref().ok().map(|(id, _)| id.clone());
            let held = minted
                .as_ref()
                .ok()
                .map(|(_, op)| op)
                .zip(me)
                .filter(|_| {
                    route.sealer.is_none()
                        && route
                            .direct
                            .as_ref()
                            .is_none_or(|(.., known)| *known == Some(false))
                })
                .and_then(|(op, me)| pending_row(op, me));
            if let Some(row) = held.clone() {
                let _ = this.update(cx, |chat, cx| chat.hold(&target, row, cx));
            }
            // how the message went: landed, held until the room can seal, or
            // refused, each in every view's words
            let sent = match minted {
                Ok((_, op)) => {
                    let mut last = None;
                    let mut record = |call: view::methods::Call| {
                        let replaced = last.replace(call.clone());
                        let (key, send) = (key.clone(), send.clone());
                        let _ = this.update(cx, |chat, cx| {
                            let draft = chat.drafts.entry(key).or_default();
                            draft.sent_call(call, &send, replaced.as_ref());
                            cx.notify();
                        });
                    };
                    deliver(&host, &route, op, &mut Handing(&mut record)).await
                }
                Err(refusal) => Sent::of(design::failure(&Err(refusal))),
            };
            let _ = this.update(cx, |chat, cx| {
                cx.notify();
                // kept since the send, in flight; were it gone, a refused
                // send still needs a draft to wait in
                if let Some((channel, ..)) = &route.direct {
                    if matches!(sent, Sent::Held(_)) {
                        let draft = chat.drafts.entry(key.clone()).or_default();
                        draft.waits_for_seal = Some(target.clone());
                    }
                    chat.read_seal(channel.clone(), cx);
                }
                let draft = chat.drafts.entry(key).or_default();
                draft.complete_send(&send);
                match sent {
                    Sent::Landed => {
                        draft.sent_files(&files);
                        draft.hush();
                        if send.to_channel {
                            draft.to_channel = false;
                        }
                        if let Target::Post { channel, .. } = &target {
                            let head = chat.info(channel).map_or(0, |info| info.head_seq);
                            chat.reads.posted.entry(channel.clone()).or_insert(head);
                        }
                        if let Target::Edit { seq, .. } = target
                            && chat
                                .menu
                                .as_ref()
                                .is_some_and(|m| m.mode == Mode::Editing && m.seq == seq)
                        {
                            chat.menu = None;
                        }
                        chat.refresh(cx);
                    }
                    Sent::Held(why) => {
                        draft.hold(HeldSend {
                            send,
                            files,
                            message: minted_id,
                            why,
                        });
                        if let Some(row) = held {
                            chat.unhold(&row.message_id);
                        }
                    }
                    // a refusal, and a doubt alike, hold the draft for the
                    // person to send again
                    Sent::Refused(said) => {
                        draft.note = said;
                        draft.failed(send);
                        draft.unsent_files(&files, message);
                        if let Some(row) = held {
                            chat.unhold(&row.message_id);
                        }
                        chat.settle(crate::settle::Moved::FILES, cx);
                    }
                }
            });
        })
        .detach();
    }

    pub(crate) fn send_held(&mut self, target: Target, cx: &mut Context<Self>) {
        let key = target.key();
        let Some(draft) = self.drafts.get_mut(&key) else {
            return;
        };
        let held = std::mem::take(&mut draft.held_sends);
        if held.is_empty() {
            return;
        }
        draft.hush();
        draft
            .in_flight
            .extend(held.iter().map(|held| held.send.clone()));
        for held in held {
            let HeldSend {
                send,
                files,
                message,
                ..
            } = held;
            self.send(key.clone(), send, files, message, target.clone(), cx);
        }
    }

    pub(crate) fn hold(&mut self, target: &Target, row: MsgRow, cx: &mut Context<Self>) {
        let Some(room) = self
            .room
            .as_mut()
            .filter(|room| room.id == target.channel())
        else {
            return;
        };
        room.pending.push(row);
        room.settle();
        // the reader's own post follows, wherever they had scrolled: the
        // list goes to its end, a room landed off its head goes live first
        let pane = match &target {
            Target::Post {
                thread: Some(root), ..
            } => crate::Pane::Thread(*root),
            _ => crate::Pane::Timeline,
        };
        let landed = pane == crate::Pane::Timeline && room.landed;
        let id = room.id.clone();
        self.drawn(pane).borrow_mut().aim = Some(crate::Aim::End);
        if landed {
            self.open(id, cx);
        }
        cx.notify();
    }

    pub(crate) fn follow_held(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut held = cx.host().subscribe::<view::methods::OpHeld>(());
            while let Some(item) = held.next().await {
                let heard = this.update(cx, |chat, cx| chat.heard_held(item, cx));
                if heard.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn heard_held(
        &mut self,
        item: Result<view::methods::Held, view::host::Error>,
        cx: &mut Context<Self>,
    ) {
        let settled = match item {
            Ok(view::methods::Held::Now { holding, ended }) => {
                for draft in self.drafts.values_mut() {
                    draft.held(&holding, &ended);
                }
                !ended.is_empty()
            }
            Ok(view::methods::Held::Ended(end)) => {
                let mut drafts = self.drafts.values_mut();
                drafts.any(|draft| draft.ended(&end))
            }
            Err(_) => {
                for draft in self.drafts.values_mut() {
                    draft.holds_nothing();
                }
                false
            }
        };
        if settled {
            self.refresh(cx);
        }
        cx.notify();
    }

    pub(crate) fn unhold(&mut self, message_id: &str) {
        let Some(room) = self.room.as_mut() else {
            return;
        };
        room.pending.retain(|row| row.message_id != message_id);
    }

    pub(crate) fn waiting_rows(&self, channel: &str) -> Vec<MsgRow> {
        let Some(me) = self.me() else {
            return Vec::new();
        };
        self.drafts
            .values()
            .flat_map(|draft| &draft.waiting)
            .filter(|waiting| waiting.target.channel() == channel)
            .filter_map(|waiting| crate::composer::waiting_row(waiting, me.clone()))
            .collect()
    }

    /// A post into a dm room the channel list doesn't hold yet: the op that
    /// opens it first. A dm id opens only through `CreateDmChannel`, named
    /// for the other person (a no-op once it is open).
    pub(crate) fn dm_to_open(&self, target: &Target) -> Option<chat::Op> {
        let Target::Post { channel, .. } = target else {
            return None;
        };
        if self.info(channel).is_some() {
            return None;
        }
        let names = self.names.ready().unwrap_or(&crate::names::NO_NAMES);
        let peer = crate::names::direct_peer_of(names, self.my_account()?, channel)?;
        let name = names
            .name(&peer)
            .map(str::to_owned)
            .unwrap_or_else(|| crate::names::unnamed(&peer));
        match peer {
            chat::Principal::Account(counterpart) if chat::is_foreign(counterpart) => {
                Some(chat::Op::CreateForeignDm { counterpart, name })
            }
            chat::Principal::Account(counterpart) => {
                Some(chat::Op::CreateDmChannel { counterpart, name })
            }
            chat::Principal::Root => None,
        }
    }
}

/// How a post reaches its room: the DM it opens first, and the seal or person it posts through.
pub(crate) struct Route {
    open_dm: Option<chat::Op>,
    sealed_edit: bool,
    sealer: Option<(crate::sealing::Shared, u64)>,
    direct: Option<(String, u64, u64, Option<bool>)>,
    unsigned: bool,
    slot: crate::member::Slot,
}

impl Chat {
    pub(crate) fn route(&mut self, target: &Target, cx: &mut Context<Self>) -> Route {
        let open_dm = self.dm_to_open(target);
        let sealer = match target {
            Target::Post { channel, .. } => self.sealer(channel),
            Target::Edit { .. } => None,
        };
        let sealed_edit =
            matches!(target, Target::Edit { channel, seq, .. } if self.sealed_at(channel, *seq));
        let direct = match target {
            Target::Post { channel, .. } if sealer.is_none() => self.direct_peer(channel),
            _ => None,
        };
        if direct.is_some() {
            self.publish_at_press(cx);
        }
        Route {
            open_dm,
            sealed_edit,
            sealer,
            direct,
            unsigned: self.seals.publication == crate::sealing::Publication::Unsupported,
            slot: self.seals.slot.clone(),
        }
    }
}

pub(crate) async fn deliver(
    host: &Host,
    route: &Route,
    op: conversations::Op,
    handing: &mut Handing<'_>,
) -> Sent {
    if let Some(open) = &route.open_dm {
        let opened = host.ask::<Submit<::chat::Chat>>(open.clone()).await;
        if let Some(said) = design::failure(&opened) {
            return Sent::Refused(format!("{} · {said}", words::OPENING_DM));
        }
    }
    if route.sealed_edit {
        return Sent::Refused(words::SEALED_NO_EDIT.to_owned());
    }
    if let Some((seal, me)) = &route.sealer {
        return Sent::of(crate::sealing::post(host, seal.clone(), *me, op, handing).await);
    }
    if let Some((channel, me, peer, known)) = &route.direct {
        let person = match crate::sealing::person(host, *peer, *known).await {
            Ok(person) => person,
            Err(refusal) => return Sent::of(design::failure(&Err(refusal))),
        };
        let sealed = match person {
            true if route.unsigned => return Sent::Refused(words::CANT_SEAL_YET.to_owned()),
            true => crate::sealing::sealed_for_post(host, &route.slot, channel, *me).await,
            false => {
                handing.post(&op);
                let posted = host.ask::<Submit<::conversations::Conversations>>(op).await;
                return Sent::of(design::failure(&posted));
            }
        };
        return match sealed {
            Ok(seal) => Sent::of(crate::sealing::post(host, seal, *me, op, handing).await),
            Err(crate::sealing::Unsealed::Held(said)) => Sent::Held(said.to_owned()),
            Err(crate::sealing::Unsealed::Said(said)) => Sent::Refused(said),
        };
    }
    handing.post(&op);
    Sent::of(design::failure(
        &host.ask::<Submit<::conversations::Conversations>>(op).await,
    ))
}

pub(crate) struct Handing<'a>(pub(crate) &'a mut dyn FnMut(view::methods::Call));

impl Handing<'_> {
    pub(crate) fn post(&mut self, op: &conversations::Op) {
        let handed =
            <Submit<::conversations::Conversations> as view::methods::Method>::encode_request(op);
        if let Ok(call) = view::methods::decode(&handed) {
            (self.0)(call);
        }
    }
}

pub(crate) enum Sent {
    Landed,
    Held(String),
    Refused(String),
}

impl Sent {
    fn of(failed: Option<String>) -> Sent {
        match failed {
            None => Sent::Landed,
            Some(said) => Sent::Refused(said),
        }
    }
}

/// Nothing a reader would miss in the draft kept under `key`: it holds no
/// send, and shows what a new one would. For an edit that is whatever it
/// holds: opening the edit seeds it with the message again.
fn spent(key: &str, draft: &Draft) -> bool {
    let unwritten = draft.field.text().is_empty()
        && draft.quote.is_none()
        && draft.note.is_empty()
        && draft.attachments.is_empty();
    (unwritten || Target::edits(key))
        && draft.failed_send.is_none()
        && draft.held_sends.is_empty()
        && draft.submitted.is_none()
        && draft.in_flight.is_empty()
        && draft.adopted.is_empty()
        && draft.unsettled.is_empty()
        && draft.queued.is_none()
        && draft.waiting.is_empty()
}
