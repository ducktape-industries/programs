//! What a press on the room's chrome writes: the channel's details, its members and notices, and
//! new channels.
use chat::{Op, PostPolicy, Principal};
use view::methods::Submitted;
use view::prelude::*;

use crate::Chat;
use crate::choices::Choice;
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
        let acting = (self.details.as_mut()).and_then(|details| details.acting.take());
        self.sent(
            Op::RenameChannel { channel_id, name },
            |_, _| {},
            acting,
            cx,
        );
    }

    pub(crate) fn act_asked(&mut self, ask: view::methods::ActAsk, cx: &mut Context<Self>) {
        let acting = view::act::Acting::new(cx.host().clone(), ask.ask);
        if chat::is_direct(&ask.item) {
            return acting.refused(format!("A direct conversation has no {}.", ask.action));
        }
        match ask.action.as_str() {
            "rename" => {
                self.open(ask.item, cx);
                if self.details.is_none() {
                    self.toggle_details(cx);
                }
                if let Some(details) = &mut self.details {
                    details.acting = Some(acting);
                }
                cx.notify();
            }
            "delete" => {
                let op = Op::SetChannelArchived {
                    channel_id: ask.item,
                    archived: true,
                };
                self.sent(op, |_, _| {}, Some(acting), cx);
            }
            action => acting.refused(format!("Chat has no {action}.")),
        }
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
        self.submit(choice.op(channel_id), cx);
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
        self.submit(choice.op_for(accounts, channel_id), cx);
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
            return;
        };
        if let Some(details) = &mut self.details {
            details.member_draft.reset("");
        }
        self.set_member(principal, true, cx);
    }

    /// The phone's Add sheet, from Add or the field's return: an account
    /// number joins the room and the sheet closes; anything else leaves
    /// the sheet open and does nothing (Expo `details.tsx`, `addTyped`).
    pub(crate) fn add_typed(&mut self, cx: &mut Context<Self>) {
        if self.typed_member().is_none() {
            return;
        }
        self.close_details_sheet();
        self.add_member(cx);
    }

    /// The phone's Rename sheet, from Rename or the field's return: it
    /// closes, and the name goes as [`Chat::rename`] sends it (Expo
    /// `details.tsx`, `rename`).
    pub(crate) fn rename_from_sheet(&mut self, cx: &mut Context<Self>) {
        self.close_details_sheet();
        self.rename(cx);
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
        self.submit(
            Op::SetMembership {
                channel_id,
                principal,
                member,
            },
            cx,
        );
    }

    /// The open room's details close, or open with the reader's choices
    /// for its notices read.
    pub(crate) fn toggle_details(&mut self, cx: &mut Context<Self>) {
        match self.details.take() {
            Some(_) => {}
            None => {
                let info = self.room_info();
                let name = info
                    .map(|info| info.channel.name.clone())
                    .unwrap_or_default();
                let rules = self.room_rules().unwrap_or_default().to_owned();
                self.details = Some(crate::Details {
                    name_draft: view::TextField::new(name),
                    rules_draft: view::TextField::new(rules),
                    description_draft: view::TextField::new(
                        self.room_description().unwrap_or_default(),
                    ),
                    metadata_pending: false,
                    member_draft: Default::default(),
                    notices_at: None,
                    sheet: None,
                    acting: None,
                });
                self.load_choices(cx);
            }
        }
        self.settle(crate::settle::Moved::PLACE, cx);
    }

    pub(crate) fn copy_text(&mut self, text: String, label: &str, cx: &mut Context<Self>) {
        if !text.is_empty() {
            cx.host().notify::<ClipboardWrite>(text);
            self.confirmation = format!("Copied {label}");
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

    /// One op to the chat program; a refusal lands in the banner.
    pub(crate) fn submit<O: Write>(&mut self, op: O, cx: &mut Context<Self>) {
        self.submit_or(op, |_, _| {}, cx);
    }

    pub(crate) fn submit_or<O: Write>(
        &mut self,
        op: O,
        undo: impl FnOnce(&mut Chat, &mut Context<Chat>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.sent(op, undo, None, cx);
    }

    fn sent<O: Write>(
        &mut self,
        op: O,
        undo: impl FnOnce(&mut Chat, &mut Context<Chat>) + 'static,
        acting: Option<view::act::Acting>,
        cx: &mut Context<Self>,
    ) {
        self.notice.clear();
        let submit = cx.host().ask::<Submit<O::To>>(op);
        cx.land(submit, |chat, result, cx| {
            cx.notify();
            match design::failure(&result) {
                None => {
                    if let Some(acting) = acting {
                        acting.done();
                    }
                    chat.refresh(cx)
                }
                Some(said) => {
                    if let Some(acting) = acting {
                        acting.refused(said.clone());
                    }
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
            return;
        }
        create.error.clear();
        create.busy = true;
        let members_only = create.members_only;
        let invited = create.invited.clone();
        let host = cx.host();
        let created = async move {
            let channel_id = host.ask::<HostId>("channel".into()).await?;
            let op = new_channel(channel_id.clone(), name, members_only, invited);
            let submitted = host.ask::<Submit<::chat::Chat>>(op).await?;
            Ok::<_, Error>((channel_id, submitted))
        };
        cx.land(created, move |chat, result, cx| {
            cx.notify();
            let problem = match result {
                Ok((id, Submitted::Applied { .. })) => {
                    let asked = chat.create.take().and_then(|create| create.asked);
                    if let Some(asked) = asked {
                        asked.made(id.clone());
                    }
                    chat.file_made(&id, folders, cx);
                    chat.reread_channels(cx);
                    chat.choose(id, cx);
                    return;
                }
                // why not, in every view's words, under the name (Expo
                // `new.tsx` `problem={said}`)
                answer => design::failure(&answer.map(|(_, submitted)| submitted))
                    .expect("only a landed write has no failure"),
            };
            if let Some(create) = &mut chat.create {
                create.busy = false;
                create.error = problem;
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
    type To: view::methods::Program<Op = Self>;
}

impl Write for Op {
    type To = ::chat::Chat;
}

impl Write for conversations::Op {
    type To = ::conversations::Conversations;
}
