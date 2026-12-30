//! Reporting a message and blocking who wrote it, through `trust_view`: what a message's menu may
//! offer of them, and the one part that asks and sends.
use conversations_contract::MsgRow;
use conversations_contract::Principal;
use trust_view::{About, Asking, Message, Someone, Trust};
use view::design::Ladder;
use view::prelude::*;

use crate::{Conversation, Pane};

impl Conversation {
    pub(crate) fn hold_trust(&mut self, cx: &mut Context<Self>) {
        self.trust = Some(cx.new(|_| Trust::default()));
    }

    pub(crate) fn trust_held(&self) -> &Entity<Trust> {
        self.trust.as_ref().expect("held since the view attached")
    }

    // The message at `seq`, for whoever may report it: an account that did not write it.
    pub(crate) fn reported(&self, pane: Pane, seq: u64) -> Option<Message> {
        let me = self.my_account()?;
        let resource = crate::place::resource(&self.room_id());
        let sealed = (self.shown(pane).row(seq)).map(MsgRow::is_sealed)?;
        let messages = self.messages(pane);
        let message = messages.iter().find(|message| message.seq == seq)?;
        let by = match message.from {
            Principal::Account(account) => Some(Someone {
                account,
                name: message.author.clone(),
            }),
            _ => None,
        };
        let mine = by.as_ref().is_some_and(|who| who.account == me);
        let stands = seq != 0 && !message.deleted && !mine;
        stands.then(|| Message {
            resource,
            seq,
            author: message.author.clone(),
            text: message.body.clone(),
            sealed,
            by,
        })
    }

    pub(crate) fn blockable(&self, pane: Pane, seq: u64) -> Option<Someone> {
        self.reported(pane, seq)?.by
    }

    pub(crate) fn report(
        &mut self,
        pane: Pane,
        seq: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(message) = self.reported(pane, seq) else {
            return;
        };
        self.close_menu();
        let asking = Asking::Report(About::Message(message));
        self.trust_held()
            .update(cx, |trust, cx| trust.ask(asking, window, cx));
    }

    pub(crate) fn block(
        &mut self,
        pane: Pane,
        seq: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(who) = self.blockable(pane, seq) else {
            return;
        };
        self.close_menu();
        self.trust_held()
            .update(cx, |trust, cx| trust.ask(Asking::Block(who), window, cx));
    }
}

pub(crate) fn over(
    chat: &Conversation,
    screen: AnyElement,
    ladder: &Ladder,
    theme: &Theme,
    cx: &App,
) -> AnyElement {
    let frame = (chat.session.chain_id.as_str(), chat.fits_frame());
    trust_view::over(chat.trust_held(), screen, frame, ladder, theme, cx)
}
