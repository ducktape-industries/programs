//! Queued RPC calls, retry routing and replies for login, chats and updates.
use crate::{Telegram, auth::decode, config, login::Screen, words};
use grammers_tl_types::{self as tl, Serializable};
use view::prelude::*;

#[derive(Clone)]
pub(crate) enum Rpc {
    SendCode,
    SignIn,
    PasswordParameters,
    CheckPassword,
    Logout,
    Export(u8, u64),
    Import,
    Dialogs,
    State,
    Difference,
    ChannelDifference(i64),
    History(crate::chats::Peer, Option<i32>, crate::history::Page),
    Discussion(crate::history::Post),
    Send {
        peer: crate::chats::Peer,
        text: String,
    },
    Read(crate::history::ReadAck),
    Details(crate::chats::Peer),
    Onlines(crate::chats::Peer),
    Pinned(crate::chats::Peer),
    File(crate::files::FileKey, i64),
    UploadPart(i64, i32),
    SendMedia(crate::chats::Peer, Option<i64>),
    Resend,
    Topics(crate::chats::Peer, bool),
    TopicIcons,
    TopicChange,
    TopicMuted(crate::chats::Peer, i32, i32),
    TopicDeleted(crate::chats::Peer, i32),
    ReadTopic(crate::topics::TopicRead),
    RecentStickers,
    StickerSets,
    StickerSet(i64),
    Archive,
    ChatLeft(crate::chats::Peer),
    ChatCleared(crate::chats::Peer),
}

#[derive(Clone)]
pub(crate) struct Call {
    pub(crate) kind: Rpc,
    pub(crate) body: Vec<u8>,
}

impl Telegram {
    pub(crate) fn call(&mut self, kind: Rpc, body: Vec<u8>, cx: &mut Context<Self>) {
        self.live.next_tag += 1;
        let tag = self.live.next_tag;
        self.live.calls.insert(
            tag,
            Call {
                kind,
                body: body.clone(),
            },
        );
        self.send_call(tag, &body);
        self.flush(cx);
        cx.notify();
    }

    pub(crate) fn send_call(&mut self, tag: u64, body: &[u8]) {
        let call_must_wait_for_connection_or_authorization_import = !self.live.ready
            || (self.live.transfer.is_some()
                && !self
                    .live
                    .calls
                    .get(&tag)
                    .is_some_and(|call| matches!(call.kind, Rpc::Import)));
        if call_must_wait_for_connection_or_authorization_import {
            return;
        }
        let body = if self.live.initialized {
            body.to_vec()
        } else {
            self.live.initialized = true;
            config::initialize(body)
        };
        self.live.connection.as_mut().unwrap().request(tag, body);
    }

    pub(crate) fn resume(&mut self, cx: &mut Context<Self>) {
        if let Some((_, _, transfer)) = &self.live.transfer {
            if let Some((tag, call)) = self
                .live
                .calls
                .iter()
                .find(|(_, call)| matches!(call.kind, Rpc::Import))
            {
                let (tag, body) = (*tag, call.body.clone());
                self.send_call(tag, &body);
                self.flush(cx);
            } else {
                let body = tl::functions::auth::ImportAuthorization {
                    id: transfer.id,
                    bytes: transfer.bytes.clone(),
                }
                .to_bytes();
                self.call(Rpc::Import, body, cx);
            }
            return;
        }
        let calls: Vec<_> = self
            .live
            .calls
            .iter()
            .map(|(tag, call)| (*tag, call.body.clone()))
            .collect();
        for (tag, body) in calls {
            self.send_call(tag, &body);
        }
        self.flush(cx);
    }

    pub(crate) fn rpc(
        &mut self,
        tag: u64,
        result: Result<Vec<u8>, tl::types::RpcError>,
        cx: &mut Context<Self>,
    ) {
        let Some(call) = self.live.calls.remove(&tag) else {
            return;
        };
        match result {
            Err(error) => {
                match call.kind {
                    Rpc::File(key, _) => {
                        self.file_failed(key, &error.error_message, cx);
                        return;
                    }
                    Rpc::Read(ack) => {
                        self.read_refused(ack);
                        cx.notify();
                        return;
                    }
                    Rpc::Details(_) | Rpc::Onlines(_) | Rpc::Pinned(_) | Rpc::TopicIcons => {
                        cx.notify();
                        return;
                    }
                    Rpc::ReadTopic(refused) => {
                        self.topic_read_refused(refused);
                        cx.notify();
                        return;
                    }
                    Rpc::Topics(_, _)
                    | Rpc::TopicChange
                    | Rpc::TopicMuted(_, _, _)
                    | Rpc::TopicDeleted(_, _) => {
                        self.topic_refused(error.error_message, cx);
                        return;
                    }
                    Rpc::RecentStickers | Rpc::StickerSets | Rpc::StickerSet(_) => {
                        self.stickers_refused(&call.kind, cx);
                        return;
                    }
                    _ => {}
                }
                if matches!(call.kind, Rpc::Import) {
                    self.import_failed();
                    self.failed = Some(error.error_message);
                    cx.notify();
                    return;
                }
                if let Some(dc) = ["PHONE_MIGRATE_", "USER_MIGRATE_", "NETWORK_MIGRATE_"]
                    .iter()
                    .find_map(|prefix| {
                        error
                            .error_message
                            .strip_prefix(prefix)
                            .and_then(|dc| dc.parse::<u8>().ok())
                    })
                {
                    let migration_dc_is_supported_and_different = (1..=crate::HOSTS.len() as u8)
                        .contains(&dc)
                        && dc != self.live.session.home;
                    if migration_dc_is_supported_and_different {
                        self.live.calls.insert(tag, call);
                        if self.live.session.user.is_some() {
                            self.call(
                                Rpc::Export(dc, tag),
                                tl::functions::auth::ExportAuthorization {
                                    dc_id: i32::from(dc),
                                }
                                .to_bytes(),
                                cx,
                            );
                        } else {
                            self.live.session.home = dc;
                            self.live.dc = Some(dc);
                            self.connect(cx);
                        }
                        return;
                    }
                }
                self.abandon_upload_call(&call.kind);
                if let Rpc::Send { peer, text } = &call.kind
                    && self
                        .history
                        .as_ref()
                        .is_some_and(|history| history.peer == *peer)
                    && self.compose.text().is_empty()
                {
                    self.compose.reset(text);
                }
                match error.error_message.as_str() {
                    "SESSION_REVOKED" | "AUTH_KEY_UNREGISTERED" | "SESSION_EXPIRED" => {
                        self.forget(Some(words::SIGNED_OUT), cx);
                        self.failed = Some(words::SESSION_ENDED.into());
                    }
                    "SESSION_PASSWORD_NEEDED" => self.call(
                        Rpc::PasswordParameters,
                        tl::functions::account::GetPassword {}.to_bytes(),
                        cx,
                    ),
                    "PHONE_NUMBER_UNOCCUPIED" | "PHONE_NUMBER_NOT_REGISTERED" => {
                        self.failed = Some(words::SIGNUP.into())
                    }
                    "PHONE_CODE_INVALID" => self.failed = Some(words::WRONG_CODE.into()),
                    "PHONE_CODE_EXPIRED" => {
                        self.screen = Screen::Phone;
                        self.failed = Some(words::EXPIRED_CODE.into());
                    }
                    "PASSWORD_HASH_INVALID" => self.failed = Some(words::WRONG_PASSWORD.into()),
                    "SRP_ID_INVALID" => self.call(
                        Rpc::PasswordParameters,
                        tl::functions::account::GetPassword {}.to_bytes(),
                        cx,
                    ),
                    _ => self.failed = Some(error.error_message),
                }
            }
            Ok(body) => {
                self.live.retry_delay = 0;
                let importing = matches!(call.kind, Rpc::Import);
                if let Err(why) = self.reply(call.kind, &body, cx) {
                    if importing {
                        self.import_failed();
                    }
                    self.failed = Some(why);
                }
            }
        }
        cx.notify();
    }

    fn import_failed(&mut self) {
        if let Some((_, tag, _)) = self.live.transfer.take() {
            let failed_transfer_call = self.live.calls.remove(&tag);
            if let Some(call) = failed_transfer_call {
                let failed_transfer_call_kind = call.kind;
                self.abandon_upload_call(&failed_transfer_call_kind);
                if let Rpc::Send { peer, text } = failed_transfer_call_kind {
                    let failed_send_can_restore_empty_draft = self
                        .history
                        .as_ref()
                        .is_some_and(|history| history.peer == peer)
                        && self.compose.text().is_empty();
                    if failed_send_can_restore_empty_draft {
                        self.compose.reset(&text);
                    }
                }
            }
        }
        self.live.dc = Some(self.live.session.home);
        self.live.connection = None;
        self.live.subscription = None;
        self.live.ready = false;
        self.status = words::IMPORT_FAILED.into();
    }

    fn reply(&mut self, kind: Rpc, body: &[u8], cx: &mut Context<Self>) -> Result<(), String> {
        match kind {
            Rpc::SendCode | Rpc::Resend => match decode::<tl::enums::auth::SentCode>(body)? {
                tl::enums::auth::SentCode::Code(code) => {
                    use tl::enums::auth::SentCodeType as Sent;
                    let (length, by_sms) = match &code.r#type {
                        Sent::App(sent) => (sent.length, false),
                        Sent::Sms(sent) => (sent.length, true),
                        Sent::Call(sent) => (sent.length, false),
                        Sent::MissedCall(sent) => (sent.length, false),
                        Sent::EmailCode(sent) => (sent.length, false),
                        Sent::FragmentSms(sent) => (sent.length, true),
                        _ => (5, false),
                    };
                    self.live.code_length = length.clamp(1, 12) as usize;
                    self.live.code_by_sms = by_sms;
                    self.live.sms_next =
                        matches!(code.next_type, Some(tl::enums::auth::CodeType::Sms));
                    let email = match code.r#type {
                        tl::enums::auth::SentCodeType::EmailCode(_) => true,
                        tl::enums::auth::SentCodeType::SetUpEmailRequired(_) => {
                            return Err(words::EMAIL_SETUP.into());
                        }
                        _ => false,
                    };
                    self.live.code_hash = code.phone_code_hash;
                    self.screen = Screen::Code { email };
                    self.status = if email {
                        words::EMAIL_CODE_SENT
                    } else {
                        words::CODE_SENT
                    }
                    .into();
                }
                tl::enums::auth::SentCode::Success(success) => {
                    self.authorized(success.authorization, cx)?
                }
                _ => return Err(words::CODE_DELIVERY.into()),
            },
            Rpc::SignIn | Rpc::CheckPassword => self.authorized(decode(body)?, cx)?,
            Rpc::PasswordParameters => {
                let tl::enums::account::Password::Password(params) = decode(body)?;
                self.live.password = Some(params);
                self.screen = Screen::Password;
                self.status = words::PASSWORD_NEEDED.into();
            }
            Rpc::State => self.state_reply(body, cx)?,
            Rpc::Difference => self.difference_reply(body, cx)?,
            Rpc::ChannelDifference(id) => self.channel_reply(id, body, cx)?,
            Rpc::Dialogs => self.dialogs_reply(body, cx)?,
            Rpc::History(peer, topic, page) => self.history_reply(peer, topic, page, body, cx)?,
            Rpc::Discussion(post) => self.discussion_reply(post, body, cx)?,
            Rpc::Topics(peer, older) => self.topics_reply(peer, older, body, cx)?,
            Rpc::TopicIcons => self.icons_reply(body)?,
            Rpc::TopicChange => self.topic_changed(body, cx)?,
            Rpc::TopicMuted(peer, topic, until) => {
                let _: bool = decode(body)?;
                self.topic_muted(peer, topic, until);
            }
            Rpc::TopicDeleted(peer, topic) => self.topic_deleted(peer, topic, body, cx)?,
            Rpc::ReadTopic(_) => {
                let _: bool = decode(body)?;
            }
            Rpc::Send { peer, text } => self.sent(peer, text, body, cx)?,
            Rpc::UploadPart(id, part) => self.upload_part_saved(id, part, body, cx)?,
            Rpc::SendMedia(peer, upload) => {
                if let Some(id) = upload {
                    self.abandon_upload(id);
                }
                self.sent(peer, String::new(), body, cx)?;
            }
            Rpc::Read(ack) => self.read_accepted(ack, body, cx)?,
            Rpc::Details(peer) => self.details_reply(peer, body, cx)?,
            Rpc::Onlines(peer) => self.onlines_reply(peer, body)?,
            Rpc::Pinned(peer) => self.pinned_reply(peer, body, cx)?,
            Rpc::File(key, offset) => self.file_reply(key, offset, body, cx)?,
            Rpc::RecentStickers => self.recent_stickers_reply(body, cx)?,
            Rpc::StickerSets => self.sticker_sets_reply(body, cx)?,
            Rpc::StickerSet(id) => self.sticker_set_reply(id, body, cx)?,
            Rpc::Archive => self.archive_reply(body, cx)?,
            Rpc::ChatLeft(peer) => self.chat_left(peer, body, cx)?,
            Rpc::ChatCleared(peer) => self.chat_cleared(peer, body, cx)?,
            Rpc::Logout => {
                let _: tl::enums::auth::LoggedOut = decode(body)?;
                self.forget(Some(words::SIGNED_OUT), cx);
            }
            Rpc::Export(dc, tag) => {
                let tl::enums::auth::ExportedAuthorization::Authorization(transfer) = decode(body)?;
                self.live.transfer = Some((dc, tag, transfer));
                self.live.dc = Some(dc);
                self.connect(cx);
            }
            Rpc::Import => {
                let authorization = decode(body)?;
                if !matches!(
                    authorization,
                    tl::enums::auth::Authorization::Authorization(_)
                ) {
                    return Err(words::SIGNUP.into());
                }
                let dc = self.live.transfer.as_ref().unwrap().0;
                self.live.session.home = dc;
                self.live.transfer = None;
                self.resume(cx);
                self.authorized(authorization, cx)?;
            }
        }
        Ok(())
    }
}
