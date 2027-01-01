//! One delivery from the Send press to the indexed message. The host owns submission; a post known
//! not to be sent, or one nothing can tell of any more, gives the author another attempt, which
//! keeps the post's message id, so it is never there twice.
use std::cell::Ref;
use std::collections::BTreeMap;

use crate::Conversation;
use crate::compose::Sent;
use crate::composer::attachments::{name_apart, stands_as};
use crate::composer::{Attaching, Draft, Send, Target, Waiting, pending_row};
use crate::sealed::HandedOn;
use crate::seals::Seal;
use conversations_contract::message::Attachment;
use conversations_contract::{KeptFile, MsgRow, Op, Unsealed};
use serde::{Deserialize, Serialize};
use view::methods::{self, Call, ChainTx, Held, HeldEnd, Submitted, TxAsk, TxRef, refusal};
use view::prelude::*;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum Stage {
    // a draft an older view kept says `Replacing` of a post whose file was picked again
    #[serde(alias = "Replacing")]
    Uploading,
    Minting,
    Direct(Option<[u8; 32]>),
    Embedded,
    Recover,
    Held,
    Unknown(Option<LastFrame>),
    Failed(String),
    Registered,
    Lost,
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

/// What the host said of the writes it holds.
#[derive(Default)]
pub(crate) enum Outbox {
    #[default]
    Unknown,
    /// Those it said it holds first, and how the ones of them that are over ended: a draft read later goes on by it.
    Held {
        holding: Vec<Call>,
        ended: Vec<HeldEnd>,
    },
    Once,
}

impl Outbox {
    /// `None`: the host tells no more of them.
    fn hears(&mut self, item: Option<&Held>) {
        match (self, item) {
            (outbox, Some(Held::Now { holding, ended })) => {
                *outbox = Self::Held {
                    holding: holding.clone(),
                    ended: ended.clone(),
                }
            }
            (Self::Held { holding, ended }, Some(Held::Ended(end))) => {
                let was_held = holding.extract_if(.., |call| *call == end.call);
                ended.extend(was_held.map(|_| end.clone()));
            }
            (Self::Held { holding, .. }, None) => holding.clear(),
            (Self::Unknown | Self::Once, _) => (),
        }
    }
}

enum Evidence {
    Receipt(methods::Outcome),
    Pending(u64),
    Expired,
    Untold,
}

impl Waiting {
    pub fn attempt(&self) -> Attempt {
        Attempt {
            key: self.target.key(),
            row: self.row.clone(),
            number: self.number,
        }
    }

    pub fn row_number(&self) -> Option<u64> {
        self.row.rsplit('/').next()?.parse().ok()
    }

    pub fn stopped(&self) -> bool {
        matches!(self.stage, Stage::Failed(_) | Stage::Lost)
    }

    pub fn counts_as_sent(&self) -> bool {
        match self.stage {
            Stage::Registered => true,
            Stage::Embedded => self.network_holds_it,
            _ => false,
        }
    }

    /// It was handed on, and no node is known to have it.
    pub fn is_held(&self) -> bool {
        let is_handed_on = matches!(
            self.stage,
            Stage::Direct(_) | Stage::Held | Stage::Recover | Stage::Embedded
        );
        is_handed_on && !self.counts_as_sent()
    }

    /// It was handed to nobody yet, and nothing is under way for a file of it: each is whole on this
    /// device, is there already, or failed, which the post says once the others are up.
    pub fn waits_to_leave(&self) -> bool {
        let is_going = matches!(self.stage, Stage::Uploading | Stage::Minting);
        let is_settled =
            |file: &Attaching| file.rests() || file.landed().is_some() || file.failed().is_some();
        is_going && self.files.iter().all(is_settled)
    }

    /// It waits so with files that have yet to set out.
    pub fn waits_with_its_files(&self) -> bool {
        let is_going = self.stage == Stage::Uploading && self.waits_to_leave();
        is_going && self.files.iter().any(Attaching::rests)
    }

    /// Why it can't go, where a file of it did not go up.
    pub fn what_failed(&self) -> Option<Stage> {
        let mut files = self.files.iter();
        let (file, why) = files.find_map(|file| Some((file, file.failed()?)))?;
        Some(Stage::Failed(crate::words::not_up(&file.name, why)))
    }

    fn is_asked_for_by_its_id(&self) -> bool {
        self.stage == Stage::Embedded || self.unsettled().is_some()
    }

    fn unsettled(&self) -> Option<Option<LastFrame>> {
        match self.stage {
            Stage::Unknown(frame) => Some(frame),
            Stage::Lost => Some(None),
            _ => None,
        }
    }

    pub fn belongs(&self, session: &Session) -> bool {
        self.owner.chain_id == session.chain_id
            && self.owner.signer == session.signer
            && self.owner.account == session.account
    }

    fn name(&self) -> &str {
        self.message_id.as_deref().unwrap_or(&self.row)
    }

    fn wants_checking(&self) -> bool {
        self.here && !self.checking && self.message_id.is_some() && self.unsettled().is_some()
    }

    fn wants_a_name(&self) -> bool {
        let is_going = self.here && self.stage == Stage::Uploading;
        is_going && self.message_id.is_none() && !self.naming
    }

    fn waits_unnamed(&self) -> bool {
        self.stage == Stage::Uploading && self.number == 0 && self.message_id.is_none()
    }

    fn goes_again(&self) -> bool {
        self.here && self.stage == Stage::Embedded && self.lost_its_embedder
    }

    /// What its writer is told where only an open message goes from here now. It stays one that goes sealed
    /// until they send it again. A text handed in goes open for nobody, so that is said first: sending
    /// again would not take it along.
    fn is_told_it_would_go_open(&mut self) -> String {
        let mut stays = None;
        for file in &mut self.files {
            if file.refuses_to_go_open() {
                let why = &crate::words::NOT_SEALED_NOT_ATTACHED;
                stays.get_or_insert_with(|| crate::words::not_up(&file.name, why));
            }
        }
        stays.unwrap_or_else(|| {
            self.may_go_open = true;
            crate::words::NOT_SEALED_NOW.to_owned()
        })
    }

    pub fn waits_for_its_seal(&self) -> bool {
        let is_waiting = (self.here && self.stage == Stage::Minting) || self.goes_again();
        is_waiting && self.message_id.is_some()
    }

    fn op(&self, id: String) -> Result<Op, Error> {
        let landed = self.files.iter().filter_map(Attaching::landed);
        self.op_with(id, landed.cloned().collect())
    }

    fn op_with(&self, id: String, files: Vec<Attachment>) -> Result<Op, Error> {
        if let Some(call) = &self.call {
            return methods::decode(&call.body).map_err(view::host::malformed);
        }
        crate::composer::op(id, &self.send, &files, &self.target)
    }

    pub fn projection(&self) -> Option<MsgRow> {
        if self.waits_unnamed() {
            return None;
        }
        let author = conversations_contract::Principal::writer(self.owner.account)?;
        let key = self.target.key();
        let files = self.files.iter().map(|file| stands_as(&key, file));
        let mut row = match self
            .op_with(self.name().to_owned(), files.collect())
            .ok()
            .and_then(|op| pending_row(&op, author.clone()))
        {
            Some(row) => row,
            None => MsgRow {
                message_id: self.name().to_owned(),
                thread: match self.target {
                    Target::Post { thread, .. } => thread,
                    _ => None,
                },
                ..MsgRow::by(author)
            },
        };
        row.root_key = crate::place::address(self.target.channel()).root_key();
        Some(row)
    }

    pub fn matches(&self, row: &MsgRow) -> bool {
        let Target::Post { channel, thread } = &self.target else {
            return false;
        };
        self.message_id.as_ref() == Some(&row.message_id)
            && row.root_key == crate::place::address(channel).root_key()
            && row.thread == *thread
            && Some(row.author.clone())
                == conversations_contract::Principal::writer(self.owner.account)
    }

    pub fn reattach(&mut self) {
        self.cut_off();
        self.is_failure_told = self.stopped();
    }

    fn stands(&mut self, here: bool) {
        let comes_here = here & !self.here;
        self.here = here;
        self.lost_its_embedder |= comes_here & (self.stage == Stage::Embedded);
    }

    /// One that never left goes on under the id it has, by which the network takes it once, where its
    /// files are up or their copies are.
    fn cut_off(&mut self) {
        self.checking = false;
        let is_unsent = matches!(
            self.stage,
            Stage::Uploading | Stage::Minting | Stage::Failed(_)
        );
        for file in self.files.iter_mut().filter(|_| is_unsent) {
            file.is_left(&crate::words::PICK_AGAIN);
        }
        let goes_on = self.message_id.is_some() && self.what_failed().is_none();
        self.stage = match &self.stage {
            Stage::Direct(_) | Stage::Held => Stage::Recover,
            Stage::Uploading | Stage::Minting if goes_on => Stage::Uploading,
            Stage::Uploading | Stage::Minting => {
                Stage::Failed(crate::words::STOPPED_BEFORE_SENDING.into())
            }
            _ => return,
        };
    }

    fn tells_a_failure(&mut self) -> bool {
        let is_news = self.here && self.stopped() && !self.is_failure_told;
        self.is_failure_told = match self.here {
            true => self.stopped(),
            false => self.is_failure_told,
        };
        is_news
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
            (Stage::Recover, Some(Held::Now { holding, ended })) => self.recovers(holding, ended),
            (Stage::Held | Stage::Lost, Some(Held::Ended(end))) if end.call == *call => {
                self.adopted(end)
            }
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

    fn recovers(&mut self, holding: &[Call], ended: &[HeldEnd]) {
        let Some(call) = self.call.as_ref().filter(|_| self.stage == Stage::Recover) else {
            return;
        };
        if holding.contains(call) {
            self.stage = Stage::Held;
            return;
        }
        match ended.iter().rev().find(|end| &end.call == call) {
            Some(end) => self.adopted(end),
            None => self.lost(),
        }
    }

    fn lost(&mut self) {
        self.stage = Stage::Unknown(None);
    }

    pub fn advance(&mut self, is_sealed: bool) -> Option<Attempt> {
        let is_going = self.here && self.stage == Stage::Uploading;
        if !is_going {
            return None;
        }
        let is_on_its_way = |file: &Attaching| file.failed().is_none() && !file.is_there(is_sealed);
        if self.files.iter().any(is_on_its_way) {
            return None;
        }
        if let Some(failed) = self.what_failed() {
            self.stage = failed;
            return None;
        }
        self.message_id.as_ref()?;
        self.stage = Stage::Minting;
        Some(self.attempt())
    }
}

pub(crate) fn row_of(key: &str, number: u64) -> String {
    format!("{key}/waiting/{number}")
}

impl Draft {
    pub fn files_leave(&self) -> bool {
        let mut waiting = self.waiting.iter().filter(|post| post.here);
        let has_files = |post: &Waiting| post.stage == Stage::Uploading && !post.files.is_empty();
        self.attachments.iter().any(Attaching::is_unfinished) || waiting.any(has_files)
    }

    pub fn is_sending(&self) -> bool {
        self.waiting.iter().any(|post| !post.stopped())
            || self.submitted.is_some()
            || self.queued.is_some()
            || !self.in_flight.is_empty()
            || !self.adopted.is_empty()
            || !self.unsettled.is_empty()
    }

    /// Whether the pane that holds it does something for it that ends with that pane: it sends a post, or uploads a file.
    pub fn is_under_way(&self) -> bool {
        let is_going_up = |file: &Attaching| !file.outlasts_its_view() & file.failed().is_none();
        let is_uploading = self.minting || self.attachments.iter().any(is_going_up);
        self.is_sending() || is_uploading
    }

    pub fn is_busy(&self) -> bool {
        let posted = self.waiting.iter().flat_map(|post| &post.files);
        let mut files = self.attachments.iter().chain(posted);
        let has_its_only_copy = self.is_said_into() || files.any(Attaching::is_held_here);
        self.is_under_way() || has_its_only_copy
    }

    /// Goes on by what the host said of the writes it holds before this draft was read.
    pub fn goes_on_by(&mut self, outbox: &Outbox) {
        match outbox {
            Outbox::Unknown => (),
            Outbox::Held { holding, ended } => {
                self.held(holding, ended);
                for post in &mut self.waiting {
                    post.recovers(holding, ended);
                }
            }
            Outbox::Once => {
                self.holds_nothing();
                for post in &mut self.waiting {
                    post.held(None);
                }
            }
        }
    }

    pub fn delivery_of(&self, attempt: &Attempt) -> Option<&Waiting> {
        self.waiting
            .iter()
            .find(|send| send.row == attempt.row && send.number == attempt.number)
    }

    pub fn delivery(&mut self, attempt: &Attempt) -> Option<&mut Waiting> {
        self.waiting
            .iter_mut()
            .find(|send| send.row == attempt.row && send.number == attempt.number)
    }
}

/// The id the reader's next post takes, asked for while they write, since a post is drawn once it has one.
#[derive(Default)]
pub(crate) enum NextName {
    #[default]
    Unasked,
    Asked {
        _id: Task<()>,
    },
    Ready(String),
}

impl NextName {
    fn take(&mut self) -> Option<String> {
        match std::mem::take(self) {
            Self::Ready(id) => Some(id),
            stands => {
                *self = stands;
                None
            }
        }
    }
}

impl Conversation {
    pub(crate) fn settle_next_name(&mut self, cx: &mut Context<Self>) {
        let is_writing = |draft: &Draft| !draft.field.text().is_empty();
        let is_written = self.drafts.values().any(|draft| is_writing(&draft));
        let is_due = is_written && matches!(self.next_name, NextName::Unasked);
        if !is_due {
            return;
        }
        let id = cx.host().fresh_id("message");
        let asked = cx.land(id, |chat, id, _| {
            chat.next_name = id.map_or(NextName::Unasked, NextName::Ready);
        });
        self.next_name = NextName::Asked { _id: asked };
    }

    pub(crate) fn capture(&mut self, target: Target, send: Send, cx: &mut Context<Self>) -> bool {
        let key = target.key();
        let channel = target.channel();
        let sealed = self.sealed(channel) || self.seals_to_an_agent(channel);
        let Some(mut draft) = self.drafts.get_mut(&key) else {
            return false;
        };
        self.delivery_number += 1;
        let mut files = std::mem::take(&mut draft.attachments);
        name_apart(&mut files);
        let kept_as = match files.is_empty() {
            true => None,
            false => draft.message_id.take(),
        };
        let message_id = kept_as.or_else(|| self.next_name.take());
        let delivery = Waiting {
            row: row_of(&key, self.delivery_number),
            send,
            target: target.clone(),
            message_id,
            files,
            stage: Stage::Uploading,
            number: 0,
            sent_at: cx.timed(|now| now),
            only_sealed: sealed || draft.only_sealed,
            may_go_open: false,
            owner: self.session.clone(),
            call: None,
            checking: false,
            naming: false,
            here: true,
            is_taken_up: false,
            lost_its_embedder: false,
            is_failure_told: false,
            network_holds_it: false,
        };
        draft.to_channel = false;
        let row = delivery.projection();
        drop(draft);
        self.read_pages_of(&delivery, cx);
        if let Some(message_id) = delivery.message_id.clone() {
            self.follow_pages_of(&delivery.row, message_id, cx);
        }
        if let Some(mut draft) = self.drafts.get_mut(&key) {
            draft.waiting.push(delivery);
        }
        if let Some(row) = row {
            self.hold(&target, row, cx);
        }
        true
    }

    pub(crate) fn name_posts(&mut self, target: &Target, cx: &mut Context<Self>) {
        let Some(draft) = self.drafts.entity(&target.key()) else {
            return;
        };
        if !draft.get().waiting.iter().any(Waiting::wants_a_name) {
            return;
        }
        let mut draft = draft.as_mut();
        for post in draft.waiting.iter_mut().filter(|post| post.wants_a_name()) {
            post.naming = true;
            let attempt = post.attempt();
            let id = cx.host().fresh_id("message");
            cx.land(id, move |chat, id, cx| chat.take_name(&attempt, id, cx))
                .detach();
        }
    }

    fn take_name(&mut self, attempt: &Attempt, id: Result<String, Error>, cx: &mut Context<Self>) {
        let Some(mut draft) = self.drafts.get_mut(&attempt.key) else {
            return;
        };
        let mut posts = draft.waiting.iter_mut();
        let Some(post) = posts.find(|post| post.row == attempt.row) else {
            return;
        };
        post.naming = false;
        let is_first_drawn = post.here && post.waits_unnamed();
        let is_going = post.stage == Stage::Uploading;
        match id {
            Ok(id) => post.message_id = Some(id),
            Err(refused) if is_going => {
                let why = design::sentence(&refused);
                let files = post.files.iter_mut();
                let files = files.filter(|file| file.is_unfinished());
                crate::attach::stop(files, &attempt.key, &why, &mut self.uploads);
                post.stage = post.what_failed().unwrap_or(Stage::Failed(why));
            }
            Err(_) => (),
        }
        if is_going && !post.here {
            post.stage = Stage::Failed(crate::words::ACCOUNT_CHANGED.into());
        }
        let target = post.target.clone();
        let row = is_first_drawn.then(|| post.projection()).flatten();
        let named = post.message_id.clone().filter(|_| post.here);
        drop(draft);
        if let Some(message_id) = named {
            self.follow_pages_of(&attempt.row, message_id, cx);
        }
        if let Some(row) = row {
            self.hold(&target, row, cx);
        }
        self.advance(&target, cx);
    }

    /// Stops each post that was to go sealed and waits for its files in a place that turned out open,
    /// before a file of it goes where everybody reads it.
    pub(crate) fn stop_what_would_go_open(&mut self, target: &Target) {
        let Some(mut draft) = self.drafts.get_mut(&target.key()) else {
            return;
        };
        let waits =
            |post: &&mut Waiting| post.here && post.stage == Stage::Uploading && post.only_sealed;
        for post in draft.waiting.iter_mut().filter(waits) {
            post.stage = Stage::Failed(post.is_told_it_would_go_open());
        }
    }

    pub(crate) fn post_minted(&mut self, attempt: Attempt, cx: &mut Context<Self>) {
        let Some(draft) = self.drafts.get(&attempt.key) else {
            return;
        };
        let handed = draft.delivery_of(&attempt).is_some_and(Waiting::goes_again);
        let ready = handed || self.record_write_ended(&draft);
        drop(draft);
        if ready {
            self.post_after_write(attempt, cx);
        }
    }

    pub(crate) fn post_after_write(&mut self, attempt: Attempt, cx: &mut Context<Self>) {
        let waits = self.drafts.get(&attempt.key).and_then(|draft| {
            let post = draft.delivery_of(&attempt)?;
            let channel = post.target.channel().to_owned();
            (post.waits_for_its_seal()).then_some((channel, post.goes_again()))
        });
        let Some((channel, goes_again)) = waits else {
            return;
        };
        let seal = self.seal_wanted(&channel, cx);
        let is_framed = self.framing.is_some();
        if (seal == Seal::Unknown) | !is_framed {
            return self.project(cx);
        }
        let is_sealed = seal == Seal::Sealed;
        let no_files = self.no_files_sealed().filter(|_| is_sealed);
        let hears = self.reads.hears;
        let embedded = hears && self.posts_by_embedder(&channel);
        let has_no_embedder_yet = goes_again && !embedded;
        if has_no_embedder_yet {
            return;
        }
        let Some(mut draft) = self.drafts.get_mut(&attempt.key) else {
            return;
        };
        let Some(post) = draft.delivery(&attempt) else {
            return;
        };
        post.only_sealed |= is_sealed;
        // one handed on before may have gone sealed by then, which its embedder's path asks first
        let would_go_open = post.only_sealed & !is_sealed & !goes_again;
        let sealed_otherwise = post
            .files
            .iter()
            .any(|file| file.goes_sealed() != is_sealed);
        let refused = match (is_sealed, hears) {
            (true, false) => Some(crate::words::SEALED_UNHEARD.to_owned()),
            _ if would_go_open => Some(post.is_told_it_would_go_open()),
            _ if sealed_otherwise => Some(crate::words::SEAL_CHANGED.to_owned()),
            _ => no_files.filter(|_| !post.files.is_empty()),
        };
        let files: Vec<KeptFile> = (post.files.iter())
            .filter(|file| file.goes_sealed())
            .filter_map(Attaching::kept)
            .cloned()
            .collect();
        let op = match (refused, post.message_id.clone()) {
            (Some(why), _) => Err(why),
            (None, id) => post
                .op(id.unwrap_or_default())
                .map_err(|error| design::sentence(&error)),
        };
        let op = match op {
            Ok(op) => op,
            Err(why) => {
                post.stage = Stage::Failed(why);
                drop(draft);
                return self.project(cx);
            }
        };
        if embedded {
            post.stage = Stage::Embedded;
            post.lost_its_embedder = false;
            let maybe_there = post.message_id.clone().filter(|_| goes_again);
            let (host, asked_of) = (cx.host(), self.embedder_start);
            let only_sealed = post.only_sealed;
            cx.land(
                async move {
                    if let Some(message_id) = maybe_there {
                        let asked = conversations_contract::ask::MessageById { message_id };
                        if host.query(asked).await?.is_some() {
                            return Ok(HandedOn::WasThere);
                        }
                    }
                    Ok(crate::sealed::post_by_embedder(&host, op, files, only_sealed).await)
                },
                move |chat, sent, cx| {
                    let Some(mut draft) = chat.drafts.get_mut(&attempt.key) else {
                        return;
                    };
                    let Some(post) =
                        (draft.delivery(&attempt)).filter(|post| post.stage == Stage::Embedded)
                    else {
                        return;
                    };
                    let has_another_begun = chat.embedder_start != asked_of;
                    post.stage = match sent {
                        Ok(HandedOn::WasThere) => {
                            let message_id = post.message_id.clone();
                            drop(draft);
                            chat.read_refused(message_id, cx);
                            return chat.drop_post(&attempt, cx);
                        }
                        Ok(HandedOn::Unheard) if has_another_begun || asked_of > 0 => {
                            post.lost_its_embedder = true;
                            drop(draft);
                            if has_another_begun {
                                chat.post_minted(attempt, cx);
                            }
                            return;
                        }
                        Ok(HandedOn::Unheard) => {
                            Stage::Failed(crate::words::HANDED_UNSENT.to_owned())
                        }
                        Ok(HandedOn::WouldGoOpen) => Stage::Failed(post.is_told_it_would_go_open()),
                        Ok(HandedOn::Answered(Sent::Landed)) => Stage::Registered,
                        Ok(HandedOn::Answered(Sent::Refused(why))) => Stage::Failed(why),
                        Err(error) => Stage::Failed(design::sentence(&error)),
                    };
                    drop(draft);
                    chat.project(cx);
                },
            )
            .detach();
        } else {
            post.call = Some(crate::compose::handed(&op));
            post.stage = Stage::Direct(None);
            let sent = (cx.host().unfelt()).ask::<Submit<conversations_contract::Contract>>(op);
            cx.land(sent, move |chat, answer, cx| {
                let authoritative =
                    chat.is_told_each_end() && matches!(answer, Ok(Submitted::Applied { .. }));
                let Some(mut draft) = chat.drafts.get_mut(&attempt.key) else {
                    return;
                };
                let Some(post) = draft.delivery(&attempt) else {
                    return;
                };
                let Stage::Direct(witness) = post.stage else {
                    return;
                };
                let carried =
                    matches!(&answer,Ok(Submitted::Refused{frame,..}) if Some(*frame)==witness);
                post.stage = post.answer(&answer, authoritative || carried);
                drop(draft);
                chat.project(cx);
                chat.check_deliveries(cx);
            })
            .detach();
        }
        drop(draft);
        self.project(cx);
    }

    pub(crate) fn hand_on(&mut self, cx: &mut Context<Self>) {
        let open = self.room_id();
        let has_its_embedder = self.reads.hears && self.posts_by_embedder(&open);
        if !has_its_embedder {
            return;
        }
        let mut held = Vec::new();
        for draft in self.drafts.values() {
            let posts = (draft.waiting.iter())
                .filter(|post| post.goes_again() && post.target.channel() == open);
            held.extend(posts.map(Waiting::attempt));
        }
        for attempt in held {
            self.post_minted(attempt, cx);
        }
    }
}

impl Conversation {
    pub(crate) fn read_refused(&mut self, message_id: Option<String>, cx: &mut Context<Self>) {
        let Some(message_id) = message_id else {
            return;
        };
        let host = cx.host();
        let asked = conversations_contract::ask::Refused { message_id };
        let refused = async move { host.query(asked).await };
        cx.land(refused, |chat, refused, cx| {
            let said: Vec<String> = (refused.iter().flatten())
                .map(crate::words::refused_beside)
                .collect();
            if said.is_empty() {
                return;
            }
            chat.notice = said.join(". ");
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn retire_indexed(&mut self, cx: &mut Context<Self>) -> bool {
        let is_open_to_all = self.room_unsealed();
        let Some(room) = &mut self.room else {
            return false;
        };
        if room.indexed.is_empty() {
            return false;
        }
        let mut copies = Vec::new();
        let is_indexed = |post: &Waiting| {
            let seen = (post.message_id.as_ref()).is_some_and(|id| room.indexed.contains(id));
            seen && post.here && post.target.channel() == room.id
        };
        let sealed: BTreeMap<String, u64> = (room.held().rows())
            .filter(|row| room.indexed.contains(&row.message_id) && row.is_sealed())
            .map(|row| (row.message_id.clone(), row.seq))
            .collect();
        let (mut landed, mut photos) = (Vec::new(), BTreeMap::new());
        for (_, draft) in self.drafts.entities() {
            if !draft.get().waiting.iter().any(is_indexed) {
                continue;
            }
            let mut draft = draft.as_mut();
            for post in (draft.waiting).extract_if(.., |post| is_indexed(post)) {
                let sealed_at = (post.message_id.as_ref()).and_then(|id| sealed.get(id));
                if let Some((seq, own)) = sealed_at.zip(post.projection()) {
                    let said = Unsealed {
                        blocks: own.blocks,
                        files: (post.files.iter())
                            .filter_map(Attaching::sealed)
                            .cloned()
                            .collect(),
                    };
                    self.opened.hold(&room.id, *seq, said);
                }
                photos.extend(post.files.iter().filter_map(Attaching::landed_photo));
                for file in &post.files {
                    crate::attach::release(file.file, cx);
                    copies.extend(file.kept().filter(|_| is_open_to_all).cloned());
                }
                landed.push(post.message_id);
            }
        }
        room.indexed.clear();
        let left = !landed.is_empty();
        if !photos.is_empty() {
            self.files_mut().photos_landed = photos;
        }
        for message_id in landed {
            self.read_refused(message_id, cx);
        }
        self.let_go_of_kept(copies, cx);
        left
    }

    pub(crate) fn reader_changed(&mut self, cx: &mut Context<Self>) {
        self.project(cx);
        self.goes_on(cx);
    }

    /// Goes on with each post of the reader that is not over, wherever it stood as it was last left.
    pub(crate) fn goes_on(&mut self, cx: &mut Context<Self>) {
        let (mut going, mut minted) = (Vec::new(), Vec::new());
        for draft in self.drafts.values() {
            for post in draft.waiting.iter().filter(|post| post.here) {
                match post.stage {
                    Stage::Uploading => going.push(post.target.clone()),
                    Stage::Minting => minted.push(post.attempt()),
                    _ => (),
                }
            }
        }
        going.dedup();
        for target in going {
            self.advance(&target, cx);
        }
        for attempt in minted {
            self.post_minted(attempt, cx);
        }
        self.check_deliveries(cx);
        self.hand_on(cx);
    }

    pub(crate) fn project(&mut self, cx: &mut Context<Self>) {
        self.retire_indexed(cx);
        let mut has_failed = false;
        for (_, draft) in self.drafts.entities() {
            draft.update(cx, |draft, _| {
                for post in &mut draft.waiting {
                    post.stands(post.belongs(&self.session));
                    has_failed |= post.tells_a_failure();
                }
            });
        }
        if has_failed {
            cx.haptic(Haptic::Failed);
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
        let rows_of = |draft: &Draft| -> Vec<MsgRow> {
            let here = (draft.waiting.iter())
                .filter(|post| post.belongs(&self.session) && post.target.channel() == channel);
            here.filter_map(Waiting::projection).collect()
        };
        let ours = self.drafts.values().flat_map(|draft| rows_of(&draft));
        let elsewhere = self.records.sent_elsewhere().flat_map(rows_of);
        ours.chain(elsewhere).collect()
    }

    /// Whether the reply waiting as `id`, this pane's or another's, was said to its channel too.
    pub(crate) fn goes_to_the_channel_too(&self, id: &str) -> bool {
        let is_it = |post: &Waiting| post.name() == id && post.send.to_channel;
        let goes_too = |draft: &Draft| draft.waiting.iter().any(is_it);
        let is_ours = self.drafts.values().any(|draft| goes_too(&draft));
        is_ours || self.records.sent_elsewhere().any(goes_too)
    }

    pub(crate) fn delivery_for(&self, id: &str, thread: Option<u64>) -> Option<Ref<'_, Waiting>> {
        let target = Target::Post {
            channel: self.room.as_ref()?.id.clone(),
            thread,
        };
        let draft = self.drafts.get(&target.key())?;
        let is_it = |post: &&Waiting| post.here && post.name() == id;
        Ref::filter_map(draft, |draft| draft.waiting.iter().find(is_it)).ok()
    }

    pub(crate) fn control_send(
        &mut self,
        attempt: &Attempt,
        control: Control,
        cx: &mut Context<Self>,
    ) {
        self.retire_indexed(cx);
        let Some(room) = &self.room else {
            return;
        };
        let Some(mut draft) = self.drafts.get_mut(&attempt.key) else {
            return;
        };
        let Some(post) = draft.delivery(attempt) else {
            return;
        };
        let available =
            post.belongs(&self.session) && post.target.channel() == room.id && post.stopped();
        if !available {
            return;
        }
        match control {
            Control::Retry => {
                if post.files.iter().any(|file| file.failed().is_some()) {
                    return;
                }
                post.number += 1;
                post.checking = false;
                post.is_taken_up = false;
                post.network_holds_it = false;
                let goes_open = std::mem::take(&mut post.may_go_open);
                post.only_sealed &= !goes_open;
                post.stage = Stage::Uploading;
                let target = post.target.clone();
                drop(draft);
                self.advance(&target, cx);
            }
            Control::Discard => {
                let kept = post.files.iter().filter_map(Attaching::kept);
                let kept: Vec<KeptFile> = kept.cloned().collect();
                let filed = post.files.iter().filter_map(Attaching::filed).collect();
                let message_id = post.message_id.clone();
                drop(draft);
                self.web_pages.is_discarded(&attempt.row);
                self.drop_post(attempt, cx);
                self.let_go_of_kept(kept, cx);
                self.take_out_of_files(message_id, filed, cx);
            }
            Control::Replace(id) => {
                let failed =
                    (post.files.iter()).find(|file| file.id == id && file.failed().is_some());
                let Some(goes_again) = failed.map(Attaching::can_go_again) else {
                    return;
                };
                if goes_again {
                    let files = post.files.iter_mut();
                    for file in files.filter(|file| file.can_go_again()) {
                        file.starts_over();
                    }
                    post.number += 1;
                    post.stage = Stage::Uploading;
                    let target = post.target.clone();
                    drop(draft);
                    return self.advance(&target, cx);
                }
                let attempt = post.attempt();
                drop(draft);
                self.replace_file(attempt, id, cx);
            }
        }
    }

    /// Takes out what was filed for a message given up on, unless the network has the message after
    /// all: one that is not confirmed may be there.
    fn take_out_of_files(
        &mut self,
        message_id: Option<String>,
        filed: Vec<(String, [u8; 32])>,
        cx: &mut Context<Self>,
    ) {
        let Some(message_id) = message_id.filter(|_| !filed.is_empty()) else {
            return;
        };
        let host = cx.host();
        let asked = conversations_contract::ask::MessageById { message_id };
        cx.land(
            async move { host.query(asked).await },
            |chat, there, cx| match there {
                Ok(None) => chat.remove_filed(filed, cx),
                Ok(Some(_)) => {}
                Err(refusal) => {
                    chat.notice = design::sentence(&refusal);
                    cx.notify();
                }
            },
        )
        .detach();
    }

    fn drop_post(&mut self, attempt: &Attempt, cx: &mut Context<Self>) {
        if let Some(mut draft) = self.drafts.get_mut(&attempt.key) {
            for post in (draft.waiting).extract_if(.., |post| post.row == attempt.row) {
                for file in post.files {
                    crate::attach::release(file.file, cx);
                }
            }
        }
        self.project(cx);
    }

    fn is_told_each_end(&self) -> bool {
        matches!(self.outbox, Outbox::Held { .. })
    }

    pub(crate) fn deliveries_held(&mut self, item: Option<&Held>, cx: &mut Context<Self>) {
        self.outbox.hears(item);
        let mut changed = false;
        for (_, draft) in self.drafts.entities() {
            draft.update(cx, |draft, _| {
                for post in &mut draft.waiting {
                    let previous = post.stage.clone();
                    post.held(item);
                    changed |= post.stage != previous;
                }
            });
        }
        if changed {
            self.project(cx);
        }
    }

    pub(crate) fn settle_deliveries(&mut self, cx: &mut Context<Self>) {
        let mut asked_for = std::collections::BTreeSet::new();
        for draft in self.drafts.values() {
            let posts = draft.waiting.iter();
            let here = posts.filter(|post| post.here && post.is_asked_for_by_its_id());
            asked_for.extend(here.filter_map(|post| post.message_id.clone()));
        }
        self.by_id.retain(|message, _| asked_for.contains(message));
        for message_id in asked_for {
            if self.by_id.contains_key(&message_id) {
                continue;
            }
            let asked = conversations_contract::ask::MessageById {
                message_id: message_id.clone(),
            };
            let of = message_id.clone();
            let watched = cx.watch(asked, move |chat, answer, cx| {
                if let Ok(row) = answer {
                    chat.network_holds(&of, row.as_ref(), cx);
                }
                chat.check_deliveries(cx);
            });
            self.by_id.insert(message_id, watched);
        }
    }

    fn network_holds(&mut self, message_id: &str, row: Option<&MsgRow>, cx: &mut Context<Self>) {
        let mut has_moved = false;
        for (_, draft) in self.drafts.entities() {
            let moves = |post: &Waiting| {
                let holds_it = row.is_some_and(|row| post.matches(row));
                let is_it = post.message_id.as_deref() == Some(message_id);
                is_it && post.network_holds_it != holds_it
            };
            if !draft.get().waiting.iter().any(moves) {
                continue;
            }
            let mut draft = draft.as_mut();
            for post in draft.waiting.iter_mut().filter(|post| moves(post)) {
                post.network_holds_it = !post.network_holds_it;
            }
            has_moved = true;
        }
        if has_moved {
            self.project(cx);
        }
    }

    pub(crate) fn check_deliveries(&mut self, cx: &mut Context<Self>) {
        if !self.session.connected {
            return;
        }
        if self.retire_indexed(cx) {
            cx.notify();
        }
        for (_, draft) in self.drafts.entities() {
            if !draft.get().waiting.iter().any(Waiting::wants_checking) {
                continue;
            }
            let mut draft = draft.as_mut();
            for post in draft
                .waiting
                .iter_mut()
                .filter(|post| post.wants_checking())
            {
                let Some(frame) = post.unsettled() else {
                    continue;
                };
                let Some(message_id) = post.message_id.clone() else {
                    continue;
                };
                post.checking = true;
                let attempt = post.attempt();
                let host = cx.host();
                let is_the_only_try = matches!(self.outbox, Outbox::Once);
                let owner = post.owner.clone();
                cx.land(
                    async move {
                        let through = match frame {
                            Some(_) => host.ask::<methods::ChainStatus>(()).await.ok(),
                            None => None,
                        };
                        let message =
                            host.query(conversations_contract::ask::MessageById { message_id });
                        let tx = async {
                            let sent = frame?.id;
                            let ask = TxAsk {
                                tx: TxRef::Hash(sent),
                                most: 0,
                            };
                            let Some(found) = host.ask::<ChainTx>(ask).await.ok()? else {
                                let (last, head) = (frame?, through?);
                                if head.chain_id != owner.chain_id {
                                    return None;
                                }
                                if head.height <= last.until {
                                    return Some(Evidence::Pending(head.height));
                                }
                                if !is_the_only_try {
                                    return None;
                                }
                                let Some(number) = owner.account else {
                                    return Some(Evidence::Untold);
                                };
                                let account =
                                    host.query(identity_role::ask::Get { number }).await.ok()?;
                                let signed_here = account.is_some_and(|account| {
                                    !matches!(
                                        account.control,
                                        identity_role::Control::Foreign { .. }
                                    )
                                });
                                return Some(match signed_here {
                                    true => Evidence::Expired,
                                    false => Evidence::Untold,
                                });
                            };
                            let receipt = found.tx.receipt?;
                            let ours = found.tx.hash == sent
                                && found.tx.target == conversations_contract::PROGRAM
                                && receipt.program == conversations_contract::PROGRAM;
                            ours.then_some(Evidence::Receipt(receipt.outcome))
                        };
                        Ok(futures::join!(message, tx))
                    },
                    move |chat, read, cx| {
                        let Some(mut draft) = chat.drafts.get_mut(&attempt.key) else {
                            return;
                        };
                        let Some(post) = draft.delivery(&attempt) else {
                            return;
                        };
                        post.checking = false;
                        let Ok((row, receipt)) = read else {
                            return;
                        };
                        let current = post.here && post.unsettled().is_some();
                        if !current {
                            return;
                        }
                        let missing = matches!(&row, Ok(None));
                        let looked = row.is_ok();
                        let receipt = match (receipt, frame) {
                            (None, None) => Some(Evidence::Untold),
                            (receipt, _) => receipt,
                        };
                        let matched = row.ok().flatten().is_some_and(|row| post.matches(&row));
                        let was_there_before = matched & post.is_taken_up;
                        if was_there_before {
                            let message_id = post.message_id.clone();
                            drop(draft);
                            chat.read_refused(message_id, cx);
                            return chat.drop_post(&attempt, cx);
                        }
                        let next = match (matched, receipt) {
                            (true, _)
                            | (_, Some(Evidence::Receipt(methods::Outcome::Applied { .. }))) => {
                                Stage::Registered
                            }
                            (false, Some(Evidence::Receipt(methods::Outcome::Rejected(error)))) => {
                                Waiting::refused(&error)
                            }
                            (false, Some(Evidence::Expired)) if missing => {
                                Stage::Failed(crate::words::NOT_REGISTERED.into())
                            }
                            (false, Some(Evidence::Pending(looked_at))) => {
                                chat.due =
                                    Some(chat.due.map_or(looked_at, |due| due.min(looked_at)));
                                return;
                            }
                            (false, Some(Evidence::Expired | Evidence::Untold)) if looked => {
                                Stage::Lost
                            }
                            (false, None | Some(Evidence::Expired | Evidence::Untold)) => return,
                        };
                        if post.stage == next {
                            return;
                        }
                        post.stage = next;
                        drop(draft);
                        chat.project(cx);
                    },
                )
                .detach();
            }
        }
    }
}
