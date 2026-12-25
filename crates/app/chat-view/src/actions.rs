//! What a press on the room's chrome writes: the channel's details, its members and notices, and
//! new channels.
use chat_contract::{Op, PostPolicy, Principal};
use view::methods::Submitted;
use view::prelude::*;

use crate::channel_meta::Text;
use crate::choices::Choice;
use crate::{Chat, words};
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
        if name.is_empty() || unchanged {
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
        self.submit_or(Op::RenameChannel { channel_id, name }, done, back, cx);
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
        self.submit(
            Op::SetChannelArchived {
                channel_id,
                archived,
            },
            words::is_archived(archived),
            cx,
        );
    }

    pub(crate) fn choose_notices(&mut self, choice: Choice, cx: &mut Context<Self>) {
        let channel_id = self.room_id();
        if channel_id.is_empty() {
            return;
        }
        if let Some(details) = &mut self.details {
            details.notices_at = None;
        }
        cx.notify();
        let is_direct = chat_contract::is_direct(&channel_id);
        let done = words::chosen(words::NOTIFICATIONS, words::choice(choice, is_direct).0);
        self.submit(choice.op(channel_id), done, cx);
    }

    pub(crate) fn step_notices(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(details) = &mut self.details {
            details.notices_at = Some(index);
            cx.notify();
        }
    }

    pub(crate) fn choice(&self, room: &str) -> Option<Choice> {
        let choices = self.choices.ready()?;
        Some(choices.get(room).copied().unwrap_or_default())
    }

    pub(crate) fn agents_choice(&self, whose: Option<u64>) -> Option<Choice> {
        let chosen = self.managed_choices.ready()?;
        let mut of = chosen
            .iter()
            .filter(|(account, _)| whose.is_none_or(|whose| whose == *account))
            .map(|(_, choice)| *choice);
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
        self.submit(choice.op_for(accounts, channel_id), done, cx);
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

    /// The member typed in the details pane joins the room.
    pub(crate) fn add_member(&mut self, cx: &mut Context<Self>) {
        let Some(principal) = self.typed_member() else {
            self.notice = "A member is an account number".into();
            return cx.notify();
        };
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
        let op = Op::SetMembership {
            channel_id,
            principal,
            member: true,
        };
        self.submit_or(op, done, back, cx);
    }

    /// The phone's Add sheet, from Add or the field's return: an account
    /// number joins the room and the sheet closes; anything else leaves
    /// the sheet open and does nothing (Expo `details.tsx`, `addTyped`).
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

    pub(crate) fn set_member(
        &mut self,
        principal: Principal,
        member: bool,
        cx: &mut Context<Self>,
    ) {
        let channel_id = self.room_id();
        if channel_id.is_empty() {
            return;
        }
        let done = words::is_member(&self.names().spoken(&principal), member);
        self.submit(
            Op::SetMembership {
                channel_id,
                principal,
                member,
            },
            done,
            cx,
        );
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

    pub(crate) fn copy_text(&mut self, text: String, label: &str, cx: &mut Context<Self>) {
        if !text.is_empty() {
            cx.host().notify::<ClipboardWrite>(text);
            self.confirmation = format!("Copied {label}");
            self.telling.results.say(self.confirmation.clone());
            cx.notify();
        }
    }

    pub(crate) fn open_link(&mut self, link: String, cx: &mut Context<Self>) {
        self.create = None;
        match crate::links::pressed_link(link, &self.session.chain_id) {
            Some(url) => cx.host().open_link(&url),
            None => cx.host().log("no link to open: the session names no chain"),
        }
    }

    // ---------- submitting ----------

    pub(crate) fn submit<O: Write>(
        &mut self,
        op: O,
        done: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.submit_or(op, done, |_, _| {}, cx);
    }

    pub(crate) fn submit_or<O: Write>(
        &mut self,
        op: O,
        done: impl Into<SharedString>,
        undo: impl FnOnce(&mut Chat, &mut Context<Chat>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let done = done.into();
        self.notice.clear();
        let submit = cx.host().ask::<Submit<O::To>>(op);
        cx.land(submit, |chat, result, cx| {
            cx.notify();
            match design::failure(&result) {
                None => chat.telling.results.say(done),
                Some(said) => {
                    chat.notice = said;
                    undo(chat, cx);
                }
            }
        })
        .detach();
    }

    pub(crate) fn create_asked(&mut self, ask: view::methods::CreateAsk, cx: &mut Context<Self>) {
        let asked = view::create::Asked::new(cx.host().clone(), ask.ask);
        if ask.label != crate::words::CHAT {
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
            create.error = "Enter a channel name".to_string();
            return cx.notify();
        }
        create.error.clear();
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
                    create.error = problem;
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

pub(crate) trait Write {
    type To: view::methods::Interface<Op = Self>;
}

impl Write for Op {
    type To = ::chat_contract::Contract;
}

impl Write for conversations_contract::Op {
    type To = ::conversations_contract::Contract;
}
