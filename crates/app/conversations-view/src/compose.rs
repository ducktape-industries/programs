//! The composer's events for one target, run through its draft: the
//! sends it makes, and which drafts are kept.
use crate::composer::{Draft, Event, MentionChoice, Outcome, Send, Target, pending_row};
use crate::names::mention_token;
use crate::{Conversation, Mode};
use conversations::MsgRow;
use conversations::message::Attachment;
use view::Host;
use view::prelude::*;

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

impl Conversation {
    // Every name a mention may carry, each marked whether the menu offers
    // it: after `@` the roster's and the room's members', after `#` the rooms.
    pub(crate) fn mention_choices(&self) -> Vec<MentionChoice> {
        let mut choices = self.custom.choices("", self.skin_tone);
        if self.names.ready().is_some() {
            choices.extend(self.people_choices());
        }
        choices
    }

    // What the menu a name typed after `sigil` opens offers: the rooms after `#`, the people
    // after `@`, the emoji `typed` names after `:`.
    pub(crate) fn naming_choices(&self, sigil: char, typed: &str) -> Vec<MentionChoice> {
        match (self.names.ready(), sigil) {
            (_, ':') => self.custom.choices(typed, self.skin_tone),
            (None, _) => Vec::new(),
            (Some(_), '#') => Vec::new(),
            (Some(_), _) => self.people_choices(),
        }
    }

    fn people_choices(&self) -> Vec<MentionChoice> {
        let Some(names) = self.names.ready() else {
            return Vec::new();
        };
        let people = crate::names::mention_choices(names, &[])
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

    pub(crate) fn composer(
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

    /// Makes the drafts agree with the screen, before every frame: each
    /// composer the frame draws has its stored draft, whatever wrote the
    /// room, the thread or the menu, so the draft a frame lowers is the one
    /// that hears what is typed into it. (An edit's is seeded with its
    /// message where its menu opens.) A draft whose composer is off screen
    /// stays while it holds something: the map is saved whole, and must
    /// not grow with every room opened or every edit begun.
    pub(crate) fn seat_drafts(&mut self) {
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
            let held = minted
                .as_ref()
                .ok()
                .map(|(_, op)| op)
                .zip(me)
                .and_then(|(op, me)| pending_row(op, me));
            if let Some(row) = held.clone() {
                let _ = this.update(cx, |chat, cx| chat.hold(&target, row, cx));
            }
            // how the message went: landed or refused, each in every view's words
            let sent = match minted {
                Ok((_, op)) => submit(&host, op).await,
                Err(refusal) => Sent::of(design::failure(&Err(refusal))),
            };
            let _ = this.update(cx, |chat, cx| {
                cx.notify();
                // kept since the send, in flight; were it gone, a refused
                // send still needs a draft to wait in
                let draft = chat.drafts.entry(key).or_default();
                draft.complete_send(&send);
                match sent {
                    Sent::Landed => {
                        draft.sent_files(&files);
                        draft.hush();
                        if send.to_channel {
                            draft.to_channel = false;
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
                    // a refusal, and a doubt alike, hold the draft for the
                    // person to send again
                    Sent::Refused(said) => {
                        draft.note = said;
                        draft.failed(send);
                        draft.unsent_files(&files, message);
                        if let Some(row) = held {
                            chat.unhold(&row.message_id);
                        }
                    }
                }
            });
        })
        .detach();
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
        self.drawn(pane).borrow_mut().aim = Some(crate::Aim::Posted);
        if landed {
            self.open(id, cx);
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
}

impl Conversation {}

pub(crate) async fn submit(host: &Host, op: conversations::Op) -> Sent {
    let posted = host.ask::<Submit<::conversations::Conversations>>(op).await;
    Sent::of(design::failure(&posted))
}

pub(crate) enum Sent {
    Landed,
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
        && draft.queued.is_none()
        && draft.waiting.is_empty()
}
