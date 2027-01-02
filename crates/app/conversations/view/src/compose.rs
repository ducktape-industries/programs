//! The composer's events for one target, run through its draft: the
//! sends it makes, and which drafts are kept.
use crate::attach::picking::Picking;
use crate::composer::{Draft, Event, MentionChoice, Outcome, Send, Target};
use crate::session::Gate;
use crate::{Conversation, Mode, Pane};
use conversations_contract::{Address, MsgRow, frame};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use view::Host;
use view::prelude::*;

/// Whether the room's composer takes the keyboard for an embedder that framed it to be written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Keyboard {
    /// The embedder asked for nothing.
    #[default]
    Unasked,
    /// The embedder asked, and the composer is not drawn yet.
    Owed,
    /// The composer took it, or a touch screen kept its keyboard down.
    Settled,
}

impl Keyboard {
    pub(crate) fn framed(self, compose: bool) -> Self {
        match (compose, self) {
            (false, _) => Self::Unasked,
            (true, Self::Unasked) => Self::Owed,
            (true, held) => held,
        }
    }

    fn settled(self) -> Self {
        match self {
            Self::Unasked => Self::Unasked,
            Self::Owed | Self::Settled => Self::Settled,
        }
    }
}

/// The embedder's last press to write, and the one the main composer last took the keyboard for.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct ToWrite {
    #[serde(skip)]
    pub(crate) asked: Option<frame::ToWrite>,
    taken: u64,
}

impl ToWrite {
    fn untaken(&self, here: &Address) -> Option<u64> {
        let asked = self.asked.as_ref().filter(|asked| asked.at == *here)?;
        (asked.press != self.taken).then_some(asked.press)
    }
}

/// Where the keyboard is after a press to write a reply, until the reply field has it. On the message
/// the press left, letters would edit it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Replying {
    #[default]
    No,
    /// The embedder is asked to open the thread.
    Asked,
    /// It rests ([`crate::ui::REST`]) until what the embedder opened takes it.
    Rests,
    /// The thread opens here.
    Here(u64),
}

impl Replying {
    pub(crate) fn is_beside(self) -> bool {
        matches!(self, Self::Asked | Self::Rests)
    }
}

fn room_mention_choices() -> impl Iterator<Item = MentionChoice> {
    let words = |mention: conversations_contract::RoomMention| {
        let words = mention.words().iter().enumerate();
        words.map(move |(at, word)| MentionChoice {
            token: format!("@{word}"),
            label: (*word).to_owned(),
            hint: Some(whom_it_calls(mention).to_owned()),
            picture: None,
            offered: true,
            sigil: '@',
            typed: at > 0,
            group: None,
            network: None,
            logo: None,
        })
    };
    conversations_contract::RoomMention::EVERY
        .into_iter()
        .flat_map(words)
}

fn whom_it_calls(mention: conversations_contract::RoomMention) -> &'static str {
    match mention {
        conversations_contract::RoomMention::Channel | conversations_contract::RoomMention::All => {
            say!(everyone_in_room)
        }
        conversations_contract::RoomMention::Here => say!(everyone_in_app_now_and),
        conversations_contract::RoomMention::Agents => {
            say!(every_agent_in_room)
        }
    }
}

impl Conversation {
    pub(crate) fn mention_choices(&self, body: &str) -> Vec<MentionChoice> {
        let mut choices = self.custom.choices("", self.skin_tone);
        choices.extend(self.people_choices());
        choices.extend(mention_view::roster::mentioned_in(self.names(), body));
        choices.extend(self.named_choices());
        choices
    }

    // What the menu a name typed after `sigil` opens offers: the rooms after `#`, the people
    // after `@`, the emoji `typed` names after `:`.
    pub(crate) fn naming_choices(&self, sigil: char, typed: &str) -> Vec<MentionChoice> {
        match sigil {
            ':' => self.custom.choices(typed, self.skin_tone),
            '#' => self.room_choices(),
            _ => self.people_choices(),
        }
    }

    fn people_choices(&self) -> Vec<MentionChoice> {
        let afar = self.room.as_ref().map_or(&[][..], |room| &room.afar);
        let people = mention_view::roster::mention_choices(self.names(), afar, self.my_account());
        let (once_typed, listed): (Vec<_>, Vec<_>) =
            room_mention_choices().partition(|choice| choice.typed);
        listed.into_iter().chain(people).chain(once_typed).collect()
    }

    pub(crate) fn composer(
        &mut self,
        target: Target,
        event: Event,
        window: &mut view::Window,
        cx: &mut Context<Self>,
    ) {
        let key = target.key();
        // the draft the frame drew; none is an event that came the tick
        // after its composer left the screen
        let Some(draft) = self.drafts.entity(&key).cloned() else {
            return;
        };
        if let Event::Key(pressed, _) = &event {
            let up = crate::shortcuts::up().matches(pressed, false);
            let leaves = up && !window.touch() && self.up_to_messages(&target, &draft.get());
            if leaves {
                window.focus(crate::ui::timeline::MESSAGE_LIST);
                return;
            }
        }
        let naming = draft.get().typed();
        let choices = match (&event, naming) {
            (Event::Action(_), Some((':', typed))) => self.naming_choices(':', &typed),
            (Event::Action(_), _) => {
                let draft = draft.get();
                let unsent = draft.failed_send.as_ref();
                self.mention_choices(unsent.map_or("", |send| &send.body))
            }
            (Event::Key(..), Some((sigil, typed))) => self.naming_choices(sigil, &typed),
            _ => Vec::new(),
        };
        let event = match event {
            Event::Dropped(files) => return self.attach(&target, files, cx),
            Event::Attach(at) => return self.open_picking(target, at, window, cx),
            event => event,
        };
        let changed = matches!(event, Event::Changed(_));
        let drew_rooms = draft.get().drew_rooms();
        let (outcome, typed, words) = draft.update(cx, |draft, cx| {
            let outcome = draft.handle(event, &key, &choices, window);
            if outcome != Outcome::Unchanged {
                cx.notify();
            }
            (outcome, draft.typed(), !draft.body().is_empty())
        });
        let names_a_room = matches!(typed, Some(('#', _)));
        if names_a_room && !drew_rooms {
            self.named.seek();
            cx.notify();
        }
        let mentions = typed.filter(|(sigil, _)| *sigil == '@');
        self.look_for_people(mentions.map(|(_, typed)| typed), cx);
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
            return self.settle_kept_drafts(cx);
        };
        match tag.as_str() {
            "send" => {
                let submitted = draft.as_mut().submitted.take();
                if let Some(send) = submitted {
                    self.send_what_is_said(target, send, cx);
                }
            }
            "leave" => {
                self.close_menu();
                cx.notify();
            }
            "paste" => self.paste(target, cx),
            tag => {
                let (act, id) = tag.split_once(':').unwrap_or_default();
                match (act, id.parse::<u64>()) {
                    ("remove", Ok(id)) => self.remove_file(&target, id, cx),
                    ("see", Ok(id)) => self.see_staged(&target, id, cx),
                    _ => {}
                }
            }
        }
    }

    /// Makes the drafts agree with the screen, before it is drawn: each
    /// composer on it has its stored draft, whatever wrote the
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
            shown.extend(room.threads.roots().map(|root| post(Some(root))));
        }
        shown.extend(self.editing().map(|target| target.key()));
        let is_over_its_composer =
            |picking: &Picking| shown.contains(&picking.target.key()) & self.may_write();
        if !self.picking.as_ref().is_none_or(is_over_its_composer) {
            self.picking = None;
            cx.notify();
        }
        self.settle_voices(&shown, cx);
        self.settle_microphone(cx);
        let has_let_go = (self.drafts).retain(|key, draft| {
            let is_shown = shown.iter().any(|shown| shown == key);
            is_shown || !spent(key, draft)
        });
        if has_let_go {
            cx.notify();
        }
        for key in shown {
            self.drafts.entry(&key, cx);
        }
    }

    /// What a draft's change asks of the conversation around it.
    pub(crate) fn settle_drafts(&mut self, cx: &mut Context<Self>) {
        self.settle_microphone(cx);
        self.settle_kept_drafts(cx);
        self.settle_quoted(cx);
        self.settle_quote_previews();
        self.settle_files(cx);
        self.settle_deliveries(cx);
        self.settle_next_name(cx);
        self.settle_typing(cx);
    }

    pub(crate) fn settle_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_reply(window);
        let Some(room) = &self.room else { return };
        let here = crate::place::in_thread(&room.id, self.alone());
        let press = self.to_write.untaken(&here);
        let is_owed = press.is_some() || self.composer_keyboard == Keyboard::Owed;
        let waits = self.write_gate() == Some(Gate::Opening) || self.is_yet_to_float();
        if !is_owed || waits {
            return;
        }
        if press.is_some() || !window.touch() {
            self.focus_field(self.alone(), window);
        }
        self.composer_keyboard = self.composer_keyboard.settled();
        if let Some(press) = press {
            self.to_write.taken = press;
            cx.notify();
        }
    }

    // The reply field stands from the thread's first frame, so what is typed while its replies are
    // read is written there.
    fn settle_reply(&mut self, window: &mut Window) {
        let threads = self.room.as_ref().map(|room| &room.threads);
        let is_open = |root: u64| threads.is_some_and(|threads| threads.contains(root));
        self.replying = match self.replying {
            Replying::Asked if window.touch() => Replying::No,
            Replying::Asked => {
                window.focus(crate::ui::REST);
                Replying::Rests
            }
            Replying::Here(root) if is_open(root) => {
                self.focus_field(Some(root), window);
                Replying::No
            }
            stands => stands,
        };
    }

    fn focus_field(&self, thread: Option<u64>, window: &mut Window) {
        if !self.writes_here() {
            return;
        }
        let channel = self.room_id();
        crate::composer::focus(window, &Target::Post { channel, thread }.key());
    }

    /// The pane whose rows `target`'s field stands under.
    pub(crate) fn written_in(&self, target: &Target) -> Pane {
        let edited_in = self.menu.as_ref().map(|menu| menu.pane);
        match target {
            Target::Post { thread, .. } => thread.map_or(Pane::Timeline, Pane::Thread),
            Target::Edit { .. } => edited_in.unwrap_or(Pane::Timeline),
        }
    }

    pub(crate) fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.as_ref().filter(|menu| menu.mode == Mode::Editing) else {
            return;
        };
        if menu.keyed {
            window.focus(crate::ui::timeline::grid_id(self, menu.pane));
        } else {
            self.focus_field(menu.pane.root(), window);
        }
        self.close_menu();
        cx.notify();
    }

    /// The message the open menu edits, as its composer's target.
    pub(crate) fn editing(&self) -> Option<Target> {
        let menu = self.menu.as_ref().filter(|m| m.mode == Mode::Editing)?;
        Some(Target::Edit {
            channel: self.room_id(),
            seq: menu.seq,
        })
    }

    pub(crate) fn post_now(&mut self, target: Target, send: Send, cx: &mut Context<Self>) {
        cx.haptic(Haptic::Tap);
        if matches!(target, Target::Post { .. }) {
            let posting = target.clone();
            if self.capture(target, send, cx) {
                self.advance(&posting, cx);
            }
            return;
        }
        self.save_edit(target, send, cx);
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
        // list goes to its end, and one short of its newest reads those first
        let pane = match &target {
            Target::Post {
                thread: Some(root), ..
            } => crate::Pane::Thread(*root),
            _ => crate::Pane::Timeline,
        };
        let is_a_window = room.landed;
        let aim = crate::Aim::Posted;
        match pane.root() {
            None if is_a_window => self.go_to_newest(aim, cx),
            Some(root) if self.is_short_of_its_newest(pane) => {
                self.read_newest_replies(root, aim, cx)
            }
            None | Some(_) => self.drawn(pane).borrow_mut().aim = Some(aim),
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
            let _ = this.update(cx, |chat, cx| chat.deliveries_held(None, cx));
        })
        .detach();
    }

    fn heard_held(
        &mut self,
        item: Result<view::methods::Held, view::host::Error>,
        cx: &mut Context<Self>,
    ) {
        let legacy =
            matches!(&item, Err(error) if error.code==view::methods::refusal::UNKNOWN_REQUEST);
        if legacy {
            self.outbox = crate::delivery::Outbox::Once;
        }
        self.deliveries_held(item.as_ref().ok(), cx);
        if legacy {
            self.check_deliveries(cx);
        }
        for mut draft in self.drafts.values_mut() {
            match &item {
                Ok(view::methods::Held::Now { holding, ended }) => draft.held(holding, ended),
                Ok(view::methods::Held::Ended(end)) => {
                    draft.ended(end);
                }
                Err(_) => draft.holds_nothing(),
            }
        }
        cx.notify();
    }
}

pub(crate) fn handed(op: &conversations_contract::Op) -> view::methods::Call {
    use ::conversations_contract::{Contract, PROGRAM};
    view::methods::Call::op::<Contract>(PROGRAM, op)
}

pub(crate) async fn submit(host: &Host, op: conversations_contract::Op) -> Sent {
    let posted = host
        .ask::<Submit<::conversations_contract::Contract>>(op)
        .await;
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
pub(crate) fn spent(key: &str, draft: &Draft) -> bool {
    draft.saying.is_none() && says_nothing(key, draft)
}

pub(crate) fn says_nothing(key: &str, draft: &Draft) -> bool {
    let unwritten = draft.field.text().is_empty()
        && draft.quote.is_none()
        && draft.note.is_empty()
        && draft.attachments.is_empty();
    (unwritten || Target::edits(key))
        && draft.failed_send.is_none()
        && draft.submitted.is_none()
        && draft.in_flight.is_empty()
        && draft.adopted.is_empty()
        && draft.unsettled.is_empty()
        && draft.queued.is_none()
        && draft.waiting.is_empty()
        && !draft.minting
}
