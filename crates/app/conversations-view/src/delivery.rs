//! One delivery from the Send press to the indexed message. The host owns submission;
//! only a known non-delivery gives the author another attempt.
use crate::Conversation;
use crate::compose::Sent;
use crate::composer::{Draft, Send, Target, Upload, Waiting, pending_row};
use conversations::{MsgRow, Op};
use serde::{Deserialize, Serialize};
use view::methods::{self, Call, ChainTx, Held, HeldEnd, Submitted, TxAsk, TxRef, refusal};
use view::prelude::*;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum Stage {
    #[default]
    Legacy,
    Asking,
    Uploading,
    Replacing,
    Minting,
    Direct(Option<[u8; 32]>),
    Embedded,
    Recover,
    Held,
    Unknown(Option<LastFrame>),
    Failed(String),
    Registered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LastFrame {
    id: [u8; 32],
    until: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Attempt {
    pub key: String,
    pub row: String,
    pub number: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Control {
    Retry,
    Discard,
    Replace(u64),
}

#[derive(Default, Clone, Copy, PartialEq)]
pub(crate) enum Outbox {
    #[default]
    Unknown,
    Held,
    Once,
}

enum Evidence {
    Receipt(methods::Outcome),
    Pending(u64),
    Expired,
}

impl Waiting {
    pub fn attempt(&self) -> Attempt {
        Attempt {
            key: self.target.key(),
            row: self.row.clone(),
            number: self.number,
        }
    }

    pub fn belongs(&self, session: &Session) -> bool {
        self.owner.chain_id == session.chain_id
            && self.owner.signer == session.signer
            && self.owner.account == session.account
    }

    pub fn comment(&self) -> bool {
        let resource = crate::place::resource(self.target.channel());
        resource.program == "ducktape-industries/pages" && resource.kind == "page"
    }

    pub fn restore(&self) -> bool {
        self.here && !self.comment() && matches!(self.stage, Stage::Failed(_))
    }

    fn op(&self, id: String) -> Result<Op, Error> {
        if let Some(call) = &self.call {
            return methods::decode(&call.body).map_err(view::host::malformed);
        }
        let files: Vec<_> = self
            .files
            .iter()
            .filter_map(|file| file.landed().cloned())
            .collect();
        crate::composer::op(id, &self.send, &files, &self.target)
    }

    pub fn projection(&self) -> Option<MsgRow> {
        if self.restore() {
            return None;
        }
        let author = chat::Principal::writer(self.owner.account)?;
        let id = self.message_id.clone().unwrap_or_else(|| self.row.clone());
        let mut row = match self
            .op(id)
            .ok()
            .and_then(|op| pending_row(&op, author.clone()))
        {
            Some(row) => row,
            None => MsgRow {
                message_id: self.row.clone(),
                thread: match self.target {
                    Target::Post { thread, .. } => thread,
                    _ => None,
                },
                ..MsgRow::by(author)
            },
        };
        row.root_key = crate::place::address(self.target.channel()).root_key();
        let names: Vec<_> = self
            .files
            .iter()
            .filter(|f| f.landed().is_none())
            .map(|f| f.name.as_str())
            .collect();
        if !names.is_empty() {
            let names = if self.comment() {
                names.join(", ")
            } else {
                crate::words::waiting_for(&names)
            };
            row.blocks.push(conversations::Block::paragraph(&names));
        }
        Some(row)
    }

    pub fn matches(&self, row: &MsgRow) -> bool {
        let Target::Post { channel, thread } = &self.target else {
            return false;
        };
        self.message_id.as_ref() == Some(&row.message_id)
            && row.root_key == crate::place::address(channel).root_key()
            && row.thread == *thread
            && Some(row.author.clone()) == chat::Principal::writer(self.owner.account)
    }

    pub fn reattach(&mut self) {
        self.checking = false;
        self.stage = match &self.stage {
            Stage::Direct(_) | Stage::Held => Stage::Recover,
            Stage::Asking | Stage::Uploading | Stage::Replacing | Stage::Minting => {
                for file in &mut self.files {
                    if file.landed().is_none() {
                        file.upload = Upload::Failed("파일을 다시 선택해 주세요.".into());
                    }
                }
                Stage::Failed("전송 전에 중단되었습니다.".into())
            }
            Stage::Embedded => Stage::Failed(
                "A send was interrupted; check the conversation before restoring it".into(),
            ),
            _ => return,
        };
    }

    fn refused(error: &Error) -> Stage {
        if matches!(
            error.code.as_str(),
            program::code::ALREADY_EXISTS | program::code::DUPLICATE
        ) {
            return Stage::Unknown(None);
        }
        Stage::Failed(design::sentence(error))
    }

    fn answer(&self, answer: &Result<Submitted, Error>, finalized: bool) -> Stage {
        if !self.comment() {
            return match design::failure(answer) {
                Some(why) => Stage::Failed(why),
                None => Stage::Registered,
            };
        }
        match answer {
            Ok(Submitted::Applied { .. }) if finalized => Stage::Registered,
            Ok(Submitted::Refused { refusal, .. }) if finalized => Self::refused(refusal),
            Ok(
                Submitted::Refused { frame, until, .. }
                | Submitted::Applied { frame, until, .. }
                | Submitted::InDoubt { frame, until },
            ) => Stage::Unknown(Some(LastFrame {
                id: *frame,
                until: *until,
            })),
            Err(error)
                if matches!(
                    error.code.as_str(),
                    refusal::SESSION_LOCKED | refusal::RPC_CLIENT | refusal::MALFORMED_REQUEST
                ) =>
            {
                Self::refused(error)
            }
            Err(_) => Stage::Unknown(None),
        }
    }

    fn adopted(&mut self, end: &HeldEnd) {
        self.stage = self.answer(&end.answer, true);
    }

    fn held(&mut self, event: Option<&Held>) {
        let Some(call) = self.call.as_ref() else {
            return;
        };
        match (&self.stage, event) {
            (Stage::Recover, Some(Held::Now { holding, ended })) => {
                if holding.contains(call) {
                    self.stage = Stage::Held;
                    return;
                }
                match ended.iter().rev().find(|end| &end.call == call) {
                    Some(end) => self.adopted(end),
                    None => self.lost(),
                }
            }
            (Stage::Held, Some(Held::Ended(end))) if end.call == *call => self.adopted(end),
            (Stage::Direct(_), Some(Held::Ended(end))) if end.call == *call => {
                if let Ok(Submitted::Refused { frame, .. }) = &end.answer {
                    self.stage = Stage::Direct(Some(*frame));
                }
            }
            (Stage::Unknown(Some(last)), Some(Held::Ended(end))) if end.call == *call => {
                let matched = matches!(&end.answer,Ok(Submitted::Refused{frame,..}|Submitted::Applied{frame,..}) if *frame==last.id);
                if matched {
                    self.adopted(end);
                }
            }
            (Stage::Recover | Stage::Held, None) => self.lost(),
            _ => (),
        }
    }

    fn lost(&mut self) {
        self.stage = if self.comment() {
            Stage::Unknown(None)
        } else {
            Stage::Failed(
                "A send was interrupted; check the conversation before restoring it".into(),
            )
        };
    }

    pub fn advance(&mut self) -> Option<Attempt> {
        if !self.here {
            return None;
        }
        if !matches!(self.stage, Stage::Uploading | Stage::Replacing) {
            return None;
        }
        let busy = self
            .files
            .iter()
            .any(|file| file.failed().is_none() && file.landed().is_none());
        if busy {
            return None;
        }
        if let Some((file, why)) = self.files.iter().find_map(|f| Some((f, f.failed()?))) {
            self.stage = Stage::Failed(crate::words::not_up(&file.name, why));
            return None;
        }
        if self.stage == Stage::Replacing {
            self.stage = Stage::Failed("첨부를 마쳤습니다. 다시 보내 주세요.".into());
            return None;
        }
        self.stage = Stage::Minting;
        Some(self.attempt())
    }
}

impl Draft {
    pub fn restorable(&self) -> bool {
        self.failed_send.is_some() || self.waiting.iter().any(Waiting::restore)
    }

    pub fn restore_send(&mut self) -> Option<Send> {
        if let Some(old) = self.failed_send.take() {
            return Some(old);
        }
        if !self.attachments.is_empty() {
            return None;
        }
        let index = self.waiting.iter().position(Waiting::restore)?;
        let delivery = self.waiting.remove(index);
        self.message_id = delivery.message_id;
        self.attachments = delivery.files;
        Some(delivery.send)
    }

    pub fn delivery(&mut self, attempt: &Attempt) -> Option<&mut Waiting> {
        self.waiting
            .iter_mut()
            .find(|send| send.row == attempt.row && send.number == attempt.number)
    }
}

impl Conversation {
    pub(crate) fn capture(
        &mut self,
        target: Target,
        send: Send,
        cx: &mut Context<Self>,
    ) -> Option<Attempt> {
        let key = target.key();
        let draft = self.drafts.get_mut(&key)?;
        self.delivery_number += 1;
        let files = std::mem::take(&mut draft.attachments);
        let message_id = if files.is_empty() {
            None
        } else {
            draft.message_id.take()
        };
        let delivery = Waiting {
            row: format!("{key}/waiting/{}", self.delivery_number),
            send,
            target: target.clone(),
            message_id,
            files,
            stage: Stage::Asking,
            number: 0,
            owner: self.session.clone(),
            call: None,
            checking: false,
            here: true,
        };
        let attempt = delivery.attempt();
        draft.to_channel = false;
        let row = delivery.projection();
        draft.waiting.push(delivery);
        if let Some(row) = row {
            self.hold(&target, row, cx);
        }
        Some(attempt)
    }

    fn delivery_mut(&mut self, attempt: &Attempt) -> Option<&mut Waiting> {
        self.drafts.get_mut(&attempt.key)?.delivery(attempt)
    }

    pub(crate) fn release_send(&mut self, attempt: Attempt, cx: &mut Context<Self>) {
        let Some(post) = self
            .delivery_mut(&attempt)
            .filter(|post| post.stage == Stage::Asking)
        else {
            return;
        };
        post.stage = Stage::Uploading;
        let target = post.target.clone();
        self.advance(&target, cx);
    }

    pub(crate) fn dispatch_post(&mut self, attempt: Attempt, cx: &mut Context<Self>) {
        let Some(post) = self.delivery_mut(&attempt) else {
            return;
        };
        if let Some(id) = post.message_id.clone() {
            return self.post_id(attempt, Ok(id), cx);
        }
        let id = cx.host().ask::<HostId>("message".into());
        cx.land(id, move |chat, id, cx| chat.post_id(attempt, id, cx))
            .detach();
    }

    fn post_id(&mut self, attempt: Attempt, id: Result<String, Error>, cx: &mut Context<Self>) {
        let Some(post) = self
            .delivery_mut(&attempt)
            .filter(|post| post.stage == Stage::Minting)
        else {
            return;
        };
        if !post.here {
            post.stage = Stage::Failed("전송 전에 계정이 바뀌었습니다.".into());
            return self.project(cx);
        }
        let op = match id.and_then(|id| {
            post.message_id = Some(id.clone());
            post.op(id)
        }) {
            Ok(op) => op,
            Err(error) => {
                post.stage = Stage::Failed(design::sentence(&error));
                return self.project(cx);
            }
        };
        let channel = post.target.channel().to_owned();
        let embedded = self.reads.hears && self.posts_by_embedder(&channel);
        let Some(post) = self.delivery_mut(&attempt) else {
            return;
        };
        if embedded {
            post.stage = Stage::Embedded;
            let host = cx.host();
            cx.land(
                async move { Ok(crate::sealed::post_by_embedder(&host, op).await) },
                move |chat, sent, cx| {
                    let Some(post) = chat
                        .delivery_mut(&attempt)
                        .filter(|post| post.stage == Stage::Embedded)
                    else {
                        return;
                    };
                    post.stage = match sent {
                        Ok(Sent::Landed) => Stage::Registered,
                        Ok(Sent::Refused(why)) => Stage::Failed(why),
                        Err(error) => Stage::Failed(design::sentence(&error)),
                    };
                    chat.project(cx);
                    chat.refresh(cx);
                },
            )
            .detach();
        } else {
            post.call = Some(Call {
                target: conversations::PROGRAM.into(),
                body: methods::encode(&op),
            });
            post.stage = Stage::Direct(None);
            let sent = cx.host().ask::<Submit<conversations::Conversations>>(op);
            cx.land(sent, move |chat, answer, cx| {
                let authoritative =
                    chat.outbox == Outbox::Held && matches!(answer, Ok(Submitted::Applied { .. }));
                let Some(post) = chat.delivery_mut(&attempt) else {
                    return;
                };
                let Stage::Direct(witness) = post.stage else {
                    return;
                };
                let carried =
                    matches!(&answer,Ok(Submitted::Refused{frame,..}) if Some(*frame)==witness);
                post.stage = post.answer(&answer, authoritative || carried);
                let done = post.stage == Stage::Registered;
                chat.project(cx);
                if done {
                    chat.refresh(cx);
                } else {
                    chat.check_deliveries(cx);
                }
            })
            .detach();
        }
        self.project(cx);
    }
}

impl Conversation {
    pub(crate) fn retire_indexed(&mut self) {
        let Some(room) = &mut self.room else {
            return;
        };
        if room.indexed.is_empty() {
            return;
        }
        for draft in self.drafts.values_mut() {
            draft.waiting.retain(|post| {
                let seen = post
                    .message_id
                    .as_ref()
                    .is_some_and(|id| room.indexed.contains(id));
                !(seen && post.here && post.target.channel() == room.id)
            });
        }
        room.indexed.clear();
    }

    pub(crate) fn reader_changed(&mut self, cx: &mut Context<Self>) {
        self.project(cx);
        let waiting: Vec<_> = self
            .drafts
            .values()
            .filter_map(|draft| {
                let post = draft.waiting.iter().find(|post| {
                    post.here && matches!(post.stage, Stage::Uploading | Stage::Replacing)
                })?;
                Some(post.target.clone())
            })
            .collect();
        for target in waiting {
            self.advance(&target, cx);
        }
        self.check_deliveries(cx);
    }

    pub(crate) fn project(&mut self, cx: &mut Context<Self>) {
        self.retire_indexed();
        for draft in self.drafts.values_mut() {
            for post in &mut draft.waiting {
                post.here = post.belongs(&self.session);
                if let Stage::Failed(why) = &post.stage {
                    match (post.restore(), draft.note == *why) {
                        (true, _) => draft.note = why.clone(),
                        (false, true) => draft.note.clear(),
                        _ => (),
                    }
                }
            }
        }
        if let Some(room) = &self.room {
            let rows = self.waiting_rows(&room.id);
            if let Some(room) = &mut self.room {
                room.pending = rows.into();
                room.settle();
            }
        }
        cx.notify();
    }

    pub(crate) fn waiting_rows(&self, channel: &str) -> Vec<MsgRow> {
        self.drafts
            .values()
            .flat_map(|draft| &draft.waiting)
            .filter(|post| post.belongs(&self.session) && post.target.channel() == channel)
            .filter_map(Waiting::projection)
            .collect()
    }

    pub(crate) fn delivery_for(&self, id: &str, thread: Option<u64>) -> Option<&Waiting> {
        let target = Target::Post {
            channel: self.room.as_ref()?.id.clone(),
            thread,
        };
        let draft = self.drafts.get(&target.key())?;
        draft
            .waiting
            .iter()
            .find(|post| post.here && post.message_id.as_ref().unwrap_or(&post.row) == id)
    }

    pub(crate) fn control_send(
        &mut self,
        attempt: &Attempt,
        control: Control,
        cx: &mut Context<Self>,
    ) {
        self.retire_indexed();
        let Some(room) = &self.room else {
            return;
        };
        let Some(draft) = self.drafts.get_mut(&attempt.key) else {
            return;
        };
        let Some(post) = draft.delivery(attempt) else {
            return;
        };
        let available = post.comment()
            && post.belongs(&self.session)
            && post.target.channel() == room.id
            && matches!(post.stage, Stage::Failed(_));
        if !available {
            return;
        }
        match control {
            Control::Retry => {
                if post.files.iter().any(|file| file.landed().is_none()) {
                    return;
                }
                post.number += 1;
                post.stage = Stage::Minting;
                let next = post.attempt();
                self.project(cx);
                self.dispatch_post(next, cx);
            }
            Control::Discard => {
                draft.waiting.retain(|post| post.row != attempt.row);
                self.project(cx);
            }
            Control::Replace(id) => {
                let failed = post
                    .files
                    .iter()
                    .any(|file| file.id == id && file.failed().is_some());
                if !failed {
                    return;
                }
                let attempt = post.attempt();
                self.replace_file(attempt, id, cx);
            }
        }
    }

    pub(crate) fn deliveries_held(&mut self, item: Option<&Held>, cx: &mut Context<Self>) {
        if item.is_some() {
            self.outbox = Outbox::Held;
        }
        let mut changed = false;
        for draft in self.drafts.values_mut() {
            for post in &mut draft.waiting {
                let previous = post.stage.clone();
                post.held(item);
                changed |= post.stage != previous;
            }
        }
        if changed {
            self.project(cx);
            self.refresh(cx);
        }
    }

    pub(crate) fn check_deliveries(&mut self, cx: &mut Context<Self>) {
        if !self.session.connected {
            return;
        }
        self.retire_indexed();
        for draft in self.drafts.values_mut() {
            for post in &mut draft.waiting {
                let Stage::Unknown(frame) = post.stage else {
                    continue;
                };
                let wants = post.here && !post.checking;
                if !wants {
                    continue;
                }
                let Some(message_id) = post.message_id.clone() else {
                    continue;
                };
                post.checking = true;
                let attempt = post.attempt();
                let host = cx.host();
                let expiry = frame.filter(|_| self.outbox == Outbox::Once);
                let owner = post.owner.clone();
                cx.land(
                    async move {
                        let through = if expiry.is_some() {
                            host.ask::<methods::ChainStatus>(()).await.ok()
                        } else {
                            None
                        };
                        let message = host.query(conversations::ask::MessageById { message_id });
                        let tx = async {
                            let frame = frame?.id;
                            let ask = TxAsk {
                                tx: TxRef::Hash(frame),
                                most: 0,
                            };
                            let Some(found) = host.ask::<ChainTx>(ask).await.ok()? else {
                                let last = expiry?;
                                let head = through?;
                                if head.chain_id != owner.chain_id {
                                    return None;
                                }
                                if head.height <= last.until {
                                    return Some(Evidence::Pending(last.until));
                                }
                                let number = owner.account?;
                                let account =
                                    host.query(identity::ask::Get { number }).await.ok()??;
                                let domestic =
                                    !matches!(account.control, identity::Control::Foreign { .. });
                                return domestic.then_some(Evidence::Expired);
                            };
                            let receipt = found.tx.receipt?;
                            let ours = found.tx.hash == frame
                                && found.tx.target == conversations::PROGRAM
                                && receipt.program == conversations::PROGRAM;
                            ours.then_some(Evidence::Receipt(receipt.outcome))
                        };
                        Ok(futures::join!(message, tx))
                    },
                    move |chat, read, cx| {
                        let Some(post) = chat.delivery_mut(&attempt) else {
                            return;
                        };
                        post.checking = false;
                        let Ok((row, receipt)) = read else {
                            return;
                        };
                        let current = post.here && matches!(post.stage, Stage::Unknown(_));
                        if !current {
                            return;
                        }
                        let missing = matches!(&row, Ok(None));
                        let matched = row.ok().flatten().is_some_and(|row| post.matches(&row));
                        post.stage = match (matched, receipt) {
                            (true, _)
                            | (_, Some(Evidence::Receipt(methods::Outcome::Applied { .. }))) => {
                                Stage::Registered
                            }
                            (false, Some(Evidence::Receipt(methods::Outcome::Rejected(error)))) => {
                                Waiting::refused(&error)
                            }
                            (false, Some(Evidence::Expired)) if missing => {
                                Stage::Failed("전송 기한 안에 등록되지 않았습니다.".into())
                            }
                            (false, Some(Evidence::Pending(until))) => {
                                chat.due = Some(chat.due.map_or(until, |other| other.min(until)));
                                return;
                            }
                            (false, None | Some(Evidence::Expired)) => return,
                        };
                        let registered = post.stage == Stage::Registered;
                        chat.project(cx);
                        if registered {
                            chat.refresh(cx);
                        }
                    },
                )
                .detach();
            }
        }
    }
}
