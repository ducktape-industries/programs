//! What a press on the room's chrome writes: the channel's details, its members and notices, and
//! new channels.
use chat_contract::{Op, PostPolicy, Principal};
use view::methods::Submitted;
use view::prelude::*;

use crate::channel_meta::Text;
use crate::choices::{self, Choice};
use crate::choosing::Whose;
use crate::{Chat, Press, words};
use std::collections::BTreeMap;

impl Chat {
    pub(crate) fn rename(&mut self, cx: &mut Context<Self>) {
        let Some(details) = &self.details else { return };
        let name = details.name_draft.text().trim().to_owned();
        let channel_id = self.room_id();
        // the name it has already is no rename (Expo `details.tsx`, `rename`)
        let unchanged = self
            .info(&channel_id)
            .is_some_and(|info| info.channel.name == name);
        let nothing_to_send = name.is_empty() | unchanged | self.is_on_its_way(Press::Rename);
        if nothing_to_send {
            return;
        }
        let done = words::renamed(&name);
        let (room, typed) = (channel_id.clone(), name.clone());
        let back = move |chat: &mut Chat, _: &mut Context<Chat>| {
            let details = chat.details_of(&room);
            let untouched = details.filter(|details| details.is_name_untouched());
            if let Some(details) = untouched {
                details.name_draft.reset(typed);
            }
        };
        let from = (channel_id.clone(), Press::Rename);
        let op = Op::RenameChannel { channel_id, name };
        self.submit_from(Some(from), op, done, back, cx);
    }

    pub(crate) fn follow_room_name(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.room_info().map(|info| info.channel.name.clone()) else {
            return;
        };
        let Some(details) = (self.details.as_mut()).filter(|details| details.name_was != name)
        else {
            return;
        };
        if details.is_name_untouched() {
            details.name_draft.reset(name.clone());
        }
        details.name_was = name;
        cx.notify();
    }

    pub(crate) fn details_of(&mut self, room: &str) -> Option<&mut crate::Details> {
        let is_open = self.room_id() == room;
        self.details.as_mut().filter(|_| is_open)
    }

    pub(crate) fn set_archived(&mut self, archived: bool, cx: &mut Context<Self>) {
        let channel_id = self.room_id();
        if channel_id.is_empty() {
            return;
        }
        let from = (channel_id.clone(), Press::Archive);
        let op = Op::SetChannelArchived {
            channel_id,
            archived,
        };
        let done = words::is_archived(archived);
        self.submit_from(Some(from), op, done, |_, _| {}, cx);
    }

    pub(crate) fn choose_notices(&mut self, choice: Choice, cx: &mut Context<Self>) {
        let channel_id = self.room_id();
        let Some(me) = self.my_account().filter(|_| !channel_id.is_empty()) else {
            return;
        };
        if let Some(details) = &mut self.details {
            details.notices_at = None;
        }
        cx.notify();
        let is_direct = chat_contract::is_direct(&channel_id);
        let done = words::chosen(&words::NOTIFICATIONS, words::choice(choice, is_direct).0);
        let op = choices::hear(vec![me], &channel_id, choice);
        self.send_choice(&[Whose::Reader], choice, op, done, cx);
    }

    pub(crate) fn step_notices(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(details) = &mut self.details {
            details.notices_at = Some(index);
            cx.notify();
        }
    }

    fn send_choice(
        &mut self,
        whose: &[Whose],
        choice: Choice,
        op: messaging_trait::act::Hear,
        done: String,
        cx: &mut Context<Self>,
    ) {
        let press = self.choosing.sends(&self.room_id(), whose, choice);
        let answered = move |chat: &mut Self, landed: bool, _: &mut Context<Self>| {
            chat.choosing.answered(press, landed);
        };
        self.submit_then(None, op, done, answered, cx);
    }

    pub(crate) fn choice(&self, room: &str) -> Option<Choice> {
        let (_, read) = self.choices.ready().filter(|(of, _)| of == room)?;
        let (_, read) = *read.first()?;
        Some(self.choosing.of(room, Whose::Reader).unwrap_or(read))
    }

    pub(crate) fn agents_choice(&self, whose: Option<u64>) -> Option<Choice> {
        let (room, chosen) = (self.room_id(), self.managed_choices.ready()?);
        let mut of = chosen
            .iter()
            .filter(|(account, _)| whose.is_none_or(|whose| whose == *account))
            .map(|(account, read)| {
                let pressed = self.choosing.of(&room, Whose::Agent(*account));
                pressed.unwrap_or(*read)
            });
        let first = of.next()?;
        of.all(|choice| choice == first).then_some(first)
    }

    pub(crate) fn choose_for_agents(
        &mut self,
        whose: Option<u64>,
        choice: Choice,
        cx: &mut Context<Self>,
    ) {
        let channel_id = self.room_id();
        let managed = self.managed_choices.ready().into_iter().flatten();
        let accounts: Vec<u64> = managed
            .map(|(account, _)| *account)
            .filter(|account| whose.is_none_or(|whose| whose == *account))
            .collect();
        if channel_id.is_empty() || accounts.is_empty() {
            return;
        }
        cx.notify();
        let heard = crate::ui::notices::heard(self, whose);
        let done = words::chosen(&heard, words::managed_choice(choice).0);
        let whose: Vec<Whose> = accounts.iter().copied().map(Whose::Agent).collect();
        let op = choices::hear(accounts, &channel_id, choice);
        self.send_choice(&whose, choice, op, done, cx);
    }

    pub(crate) fn open_notices_menu(&mut self, whose: Option<u64>, cx: &mut Context<Self>) {
        let held = self.agents_choice(whose);
        let mut offered = crate::ui::notices::OFFERED.iter();
        let active = offered
            .position(|choice| Some(*choice) == held)
            .unwrap_or_default();
        self.notices_menu = Some(crate::NoticesMenu {
            whose,
            at: None,
            active,
        });
        cx.notify();
    }

    pub(crate) fn place_notices_menu(
        &mut self,
        button: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = &mut self.notices_menu else {
            return;
        };
        if menu.at.is_none() {
            menu.at = Some(button.bottom_left());
            window.focus(crate::ui::notices::MENU);
            cx.notify();
        }
    }

    pub(crate) fn move_in_notices_menu(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.notices_menu {
            menu.active = index;
            cx.notify();
        }
    }

    pub(crate) fn close_notices_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.notices_menu.take() {
            window.focus(crate::ui::notices::pick_id(menu.whose));
            cx.notify();
        }
    }

    pub(crate) fn pick_in_notices_menu(
        &mut self,
        whose: Option<u64>,
        choice: Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_notices_menu(window, cx);
        self.choose_for_agents(whose, choice, cx);
    }

    /// The member the details' field names, if what it holds is an
    /// account number.
    pub(crate) fn typed_member(&self) -> Option<Principal> {
        let typed = self.details.as_ref()?.member_draft.text();
        Principal::parse(&typed)
    }

    /// The account number typed joins the room; a name typed is picked from those it finds.
    pub(crate) fn add_member(&mut self, cx: &mut Context<Self>) {
        if let Some(principal) = self.typed_member() {
            self.seat_member(principal, cx);
        }
    }

    /// `principal` joins the room; what was typed to find them comes back if that is refused.
    pub(crate) fn seat_member(&mut self, principal: Principal, cx: &mut Context<Self>) {
        let channel_id = self.room_id();
        let Some(details) = &mut self.details else {
            return;
        };
        let typed = details.member_draft.text();
        details.member_draft.reset("");
        let room = channel_id.clone();
        let back = move |chat: &mut Chat, _: &mut Context<Chat>| {
            let details = chat.details_of(&room);
            let empty = details.filter(|details| details.member_draft.text().is_empty());
            if let Some(details) = empty {
                details.member_draft.reset(typed);
            }
        };
        let done = words::is_member(&self.names().spoken(&principal), true);
        let from = (channel_id.clone(), Press::Member);
        let op = Op::SetMembership {
            channel_id,
            principal,
            member: true,
        };
        self.submit_from(Some(from), op, done, back, cx);
    }

    /// The phone's Add sheet, from Add or the field's return: an account
    /// number joins the room and the sheet closes; anything else leaves
    /// the sheet open, where the people it finds stand under the field.
    pub(crate) fn add_typed(&mut self, cx: &mut Context<Self>) {
        if self.typed_member().is_none() {
            return;
        }
        self.add_member(cx);
        self.close_details_sheet();
    }

    /// The phone's Rename sheet, from Rename or the field's return: it
    /// closes, and the name goes as [`Chat::rename`] sends it (Expo
    /// `details.tsx`, `rename`).
    pub(crate) fn rename_from_sheet(&mut self, cx: &mut Context<Self>) {
        self.rename(cx);
        self.close_details_sheet();
    }

    pub(crate) fn unseat_member(&mut self, principal: Principal, cx: &mut Context<Self>) {
        let channel_id = self.room_id();
        let nothing_to_send = channel_id.is_empty() | self.is_leaving(&principal);
        if nothing_to_send {
            return;
        }
        let control = match principal {
            Principal::Account(account) => Some(Press::Remove(account)),
            Principal::Root => None,
        };
        let from = control.map(|control| (channel_id.clone(), control));
        let done = words::is_member(&self.names().spoken(&principal), false);
        let op = Op::SetMembership {
            channel_id,
            principal,
            member: false,
        };
        self.submit_from(from, op, done, |_, _| {}, cx);
    }

    /// The open room's details close, or open with the reader's choices
    /// for its notices read.
    pub(crate) fn toggle_details(&mut self, cx: &mut Context<Self>) {
        match self.details.take() {
            Some(_) => {}
            None => {
                self.reader_opened_a_page_of_the_room();
                let info = self.room_info();
                let name = info
                    .map(|info| info.channel.name.clone())
                    .unwrap_or_default();
                self.unsaved.begin();
                self.details = Some(crate::Details {
                    name_draft: view::TextField::new(name.clone()),
                    name_was: name,
                    rules_draft: self.text_to_write(Text::Instructions),
                    description_draft: self.text_to_write(Text::Description),
                    ..Default::default()
                });
            }
        }
        cx.notify();
    }

    pub(crate) fn open_link(&mut self, link: String, cx: &mut Context<Self>) {
        self.create = None;
        match self.pressed_link(link) {
            Some(url) => cx.host().open_link(&url),
            None => cx.host().log("no link to open: the session names no chain"),
        }
    }

    // ---------- submitting ----------

    pub(crate) fn submit_or<O: Write>(
        &mut self,
        op: O,
        done: impl Into<SharedString>,
        undo: impl FnOnce(&mut Chat, &mut Context<Chat>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.submit_from(None, op, done, undo, cx);
    }

    /// Whether what this control sent about the open room is on its way.
    pub(crate) fn is_on_its_way(&self, control: Press) -> bool {
        self.pressed.contains(&(self.room_id(), control))
    }

    /// Whether `principal`'s removal from the open room is on its way.
    pub(crate) fn is_leaving(&self, principal: &Principal) -> bool {
        match principal {
            Principal::Account(account) => self.is_on_its_way(Press::Remove(*account)),
            Principal::Root => false,
        }
    }

    pub(crate) fn submit_from<O: Write>(
        &mut self,
        from: Option<(String, Press)>,
        op: O,
        done: impl Into<SharedString>,
        undo: impl FnOnce(&mut Chat, &mut Context<Chat>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let answered = |chat: &mut Chat, landed: bool, cx: &mut Context<Chat>| {
            if !landed {
                undo(chat, cx);
            }
        };
        self.submit_then(from, op, done, answered, cx);
    }

    /// Sends `op`, and while it is on its way the control it came from says so in that room.
    /// `answered` hears whether it landed.
    fn submit_then<O: Write>(
        &mut self,
        from: Option<(String, Press)>,
        op: O,
        done: impl Into<SharedString>,
        answered: impl FnOnce(&mut Chat, bool, &mut Context<Chat>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let done = done.into();
        self.notice.clear();
        self.pressed.extend(from.clone());
        let sent = op.sent(cx.host());
        cx.land(sent, move |chat, result, cx| {
            chat.pressed.retain(|press| Some(press) != from.as_ref());
            cx.notify();
            let failure = design::failure(&result);
            let landed = failure.is_none();
            match failure {
                None => chat.telling.results.say(done),
                Some(said) => chat.notice = said,
            }
            answered(chat, landed, cx);
        })
        .detach();
    }

    pub(crate) fn create_asked(&mut self, ask: view::methods::CreateAsk, cx: &mut Context<Self>) {
        let asked = view::create::Asked::new(cx.host().clone(), ask.ask);
        if !Self::CREATES.contains(&ask.label.as_str()) {
            return;
        }
        self.begin_create();
        if let Some(create) = &mut self.create {
            create.asked = Some(asked);
        }
        cx.notify();
    }

    /// The create dialog's channel: the host names it, chat opens it.
    pub(crate) fn create_channel(&mut self, cx: &mut Context<Self>) {
        let ready = self.holds_account() && self.session.connected;
        let Some(create) = self.create.as_mut().filter(|create| ready && !create.busy) else {
            return;
        };
        let (folders, name) = crate::filed::folders_named(create.name.text().trim());
        if name.is_empty() || name.contains('\0') {
            create.problem = Some(crate::Unmade::Nameless);
            return cx.notify();
        }
        create.problem = None;
        create.busy = true;
        let form = create.form.clone();
        cx.notify();
        let members_only = create.members_only;
        let invited = create.invited.clone();
        let host = cx.host();
        let created = async move {
            let channel_id = host.fresh_id("channel").await?;
            let op = new_channel(channel_id.clone(), name, members_only, invited);
            let submitted = host.ask::<Submit<::chat_contract::Contract>>(op).await?;
            Ok::<_, Error>((channel_id, submitted))
        };
        cx.land(created, move |chat, result, cx| {
            cx.notify();
            let is_open =
                |create: &mut crate::ChannelCreate| std::rc::Rc::ptr_eq(&create.form, &form);
            let problem = match result {
                Ok((id, Submitted::Applied { .. })) => {
                    chat.file_made(&id, folders, cx);
                    if let Some(create) = chat.create.take_if(is_open) {
                        if let Some(asked) = create.asked {
                            asked.made(id.clone());
                        }
                        chat.choose(id, cx);
                    }
                    return;
                }
                // why not, in every view's words, under the name (Expo
                // `new.tsx` `problem={said}`)
                answer => design::failure(&answer.map(|(_, submitted)| submitted))
                    .expect("only a landed write has no failure"),
            };
            match chat.create.as_mut() {
                Some(create) if std::rc::Rc::ptr_eq(&create.form, &form) => {
                    create.busy = false;
                    create.problem = Some(crate::Unmade::Refused(problem));
                }
                _ => chat.notice = problem,
            }
        })
        .detach();
    }
}

fn new_channel(
    channel_id: String,
    name: String,
    members_only: bool,
    invited: Vec<Principal>,
) -> Op {
    let post_policy = match members_only {
        true => PostPolicy::MembersOnly,
        false => PostPolicy::Open,
    };
    match invited.is_empty() {
        true => Op::CreateChannel {
            channel_id,
            name,
            post_policy,
        },
        false => Op::CreateChannelInviting {
            channel_id,
            name,
            post_policy,
            meta: BTreeMap::new(),
            invited,
        },
    }
}

/// What a press sends, to the program that takes it.
pub(crate) trait Write {
    fn sent(self, host: Host) -> impl Future<Output = Result<Submitted, Error>> + 'static;
}

impl Write for Op {
    fn sent(self, host: Host) -> impl Future<Output = Result<Submitted, Error>> + 'static {
        host.ask::<Submit<::chat_contract::Contract>>(self)
    }
}

impl Write for agents_trait::act::AskAgain {
    fn sent(self, host: Host) -> impl Future<Output = Result<Submitted, Error>> + 'static {
        host.send(self)
    }
}

impl Write for agents_trait::act::ClearNotes {
    fn sent(self, host: Host) -> impl Future<Output = Result<Submitted, Error>> + 'static {
        host.send(self)
    }
}

impl Write for messaging_trait::act::Hear {
    fn sent(self, host: Host) -> impl Future<Output = Result<Submitted, Error>> + 'static {
        host.send(self)
    }
}
