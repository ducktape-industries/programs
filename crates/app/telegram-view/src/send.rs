use crate::{
    Telegram,
    auth::decode,
    chats::{Dialog, Peer, message_peer},
    history::Message,
    random,
    rpc::Rpc,
};
use grammers_tl_types::{self as tl, Serializable};
use view::Window;
use view::prelude::*;

impl Telegram {
    pub(crate) fn send_media(
        &mut self,
        peer: Peer,
        topic: Option<i32>,
        reply: Option<i32>,
        media: tl::enums::InputMedia,
        upload: Option<i64>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let body = tl::functions::messages::SendMedia {
            silent: false,
            background: false,
            clear_draft: false,
            noforwards: false,
            update_stickersets_order: false,
            invert_media: false,
            allow_paid_floodskip: false,
            peer: self.input_peer(peer)?,
            reply_to: crate::topics::reply_to(topic, self.is_forum(peer), reply),
            media,
            message: String::new(),
            random_id: i64::from_le_bytes(random::bytes()),
            reply_markup: None,
            entities: None,
            schedule_date: None,
            schedule_repeat_period: None,
            send_as: None,
            quick_reply_shortcut: None,
            effect: None,
            allow_paid_stars: None,
            suggested_post: None,
        }
        .to_bytes();
        self.call(Rpc::SendMedia(peer, upload), body, cx);
        Ok(())
    }
    pub(crate) fn send_text(&mut self, cx: &mut Context<Self>) {
        let Some(history) = &self.history else {
            return;
        };
        let send_is_unavailable_or_signed_out =
            !self.live.ready || self.live.session.user.is_none();
        if send_is_unavailable_or_signed_out {
            return;
        }
        let text = self.compose.text();
        if text.trim().is_empty() {
            return;
        }
        let (peer, topic) = (history.peer, history.topic);
        let input = match self.input_peer(peer) {
            Ok(input) => input,
            Err(why) => {
                self.failed = Some(why);
                cx.notify();
                return;
            }
        };
        let reply = self.take_reply(peer, topic);
        let body = tl::functions::messages::SendMessage {
            no_webpage: false,
            silent: false,
            background: false,
            clear_draft: false,
            noforwards: false,
            update_stickersets_order: false,
            invert_media: false,
            allow_paid_floodskip: false,
            peer: input,
            reply_to: crate::topics::reply_to(topic, self.is_forum(peer), reply),
            message: text.clone(),
            random_id: i64::from_le_bytes(random::bytes()),
            reply_markup: None,
            entities: None,
            schedule_date: None,
            schedule_repeat_period: None,
            send_as: None,
            quick_reply_shortcut: None,
            effect: None,
            allow_paid_stars: None,
            suggested_post: None,
            rich_message: None,
        }
        .to_bytes();
        self.compose.reset("");
        self.failed = None;
        self.call(Rpc::Send { peer, text }, body, cx);
    }

    pub(crate) fn reply_to_message(
        &mut self,
        id: i32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(history) = &mut self.history else {
            return;
        };
        history.replying = Some(id);
        window.focus("compose");
        cx.notify();
    }

    pub(crate) fn cancel_reply(&mut self, cx: &mut Context<Self>) {
        if let Some(history) = &mut self.history {
            history.replying = None;
        }
        cx.notify();
    }

    pub(crate) fn take_reply(&mut self, peer: Peer, topic: Option<i32>) -> Option<i32> {
        self.history
            .as_mut()
            .filter(|history| history.peer == peer && history.topic == topic)?
            .replying
            .take()
    }

    pub(crate) fn sent(
        &mut self,
        peer: Peer,
        text: String,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let detached = self
            .history
            .as_ref()
            .is_some_and(|history| history.peer == peer && history.newer);
        if detached {
            self.back_to_latest(cx);
        }
        let updates = decode::<tl::enums::Updates>(body)?;
        if let tl::enums::Updates::UpdateShortSentMessage(sent) = &updates {
            let me = Peer::User(self.live.session.user.unwrap());
            let mut row = Message::plain(sent.id, me, sent.date, text.clone(), true);
            row.media = sent
                .media
                .as_ref()
                .and_then(|media| crate::history::media(media, false));
            self.list_dialog(Dialog::of(peer, row.clone()));
            if let Some(history) = &mut self.history {
                let history_is_for_sent_peer = history.peer == peer;
                if history_is_for_sent_peer {
                    history.to_end();
                    history.messages.insert(sent.id, row);
                }
            }
        }
        self.receive_updates(updates, cx);
        if let Some(history) = &self.history {
            let history_is_for_sent_peer = history.peer == peer;
            if history_is_for_sent_peer {
                history.to_end();
            }
        }
        cx.notify();
        Ok(())
    }

    fn list_dialog(&mut self, dialog: Dialog) {
        let unlisted_comments_group = self
            .history
            .as_ref()
            .is_some_and(|history| history.peer == dialog.peer && history.comments.is_some())
            && !self.chats.dialogs.iter().any(|old| old.peer == dialog.peer);
        if !unlisted_comments_group {
            self.upsert_dialog(dialog);
        }
    }

    pub(crate) fn show_message(
        &mut self,
        message: tl::enums::Message,
        new: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(peer) = message_peer(&message, self.live.session.user) {
            let row = Message::parse(&message, self.live.session.user, peer);
            self.topic_arrived(peer, &message, &row, new);
            self.arrived(peer, row, new, cx);
            self.cache_message(message, cx);
        }
    }

    pub(crate) fn arrived(&mut self, peer: Peer, row: Message, new: bool, cx: &mut Context<Self>) {
        self.stop_typing(peer, row.sender);
        let id = row.id;
        let incoming = new && !row.out;
        self.list_dialog(Dialog::of(peer, row.clone()));
        let unread_dialog = self
            .chats
            .dialogs
            .iter_mut()
            .find(|dialog| dialog.peer == peer)
            .filter(|_| incoming);
        if let Some(dialog) = unread_dialog {
            dialog.state.unread += 1;
        }
        let open = self
            .history
            .as_ref()
            .is_some_and(|history| history.peer == peer && history.takes(&row));
        if open {
            if let Some(history) = &mut self.history {
                history.messages.insert(id, row);
            }
            if incoming {
                self.mark_read(peer, id, cx);
            }
        }
    }
}
