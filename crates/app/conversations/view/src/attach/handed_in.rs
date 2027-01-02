//! A text its reader pressed for in the view that embeds this one, such as a mail they have open there. This
//! view asks for it ([`NEXT_TEXT`]) and is answered once there is one, puts it among the files of what is
//! written here where that goes sealed, and asks for the one after it.
use borsh::{BorshDeserialize, BorshSerialize};
use conversations_contract::{Address, frame};
use files_trait::BLOB_KIND;
use seal::segments::{self, SEGMENT};
use serde::{Deserialize, Serialize};
use view::methods::{FrameAsk, FrameAsking};
use view::prelude::*;

use super::Incoming;
use crate::Conversation;
use crate::composer::Target;
use crate::session::Gate;

/// The ask of whoever embeds a conversation and sends what is written in it: a [`NextText`], answered with a
/// [`HandedText`], or with nothing where none is to come. conversations' README has it for whoever answers it.
pub(crate) const NEXT_TEXT: &str = "conversations.next_text";

/// The text for what is written `at` a place, once the one of the id `after` ended there.
#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct NextText {
    pub(crate) at: Address,
    pub(crate) after: Option<String>,
}

/// Each press for a text has an `id` of its own. `of` is the link of what the text is of, and `name` what it
/// is called as a file.
#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct HandedText {
    pub(crate) id: String,
    pub(crate) of: String,
    pub(crate) name: String,
    pub(crate) text: String,
}

/// Where the next text was asked for, and the last one that was attached or refused.
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct HandedIn {
    #[serde(skip)]
    asked_at: Option<Address>,
    #[serde(skip)]
    asking: Option<Task<()>>,
    /// The text that waits here until it is known how this place's messages go.
    #[serde(skip)]
    waits: Option<String>,
    ended: Option<String>,
}

/// A chunk blob for each segment of `text`, sealed under `key`.
pub(super) fn sealed_chunks(text: &str, key: &[u8; 32]) -> Vec<NewBlob> {
    let count = segments::count(text.len() as u64);
    let parts = text.as_bytes().chunks(SEGMENT as usize);
    let chunk = |(index, part): (u64, &[u8])| {
        let sealed = segments::seal(key, index, index + 1 == count, part);
        let sealed = sealed.expect("a segment under a key of its own seals");
        NewBlob {
            kind: BLOB_KIND.into(),
            body: BlobBody::Bytes(sealed),
        }
    };
    (0..).zip(parts).map(chunk).collect()
}

impl Conversation {
    pub(crate) fn settle_handed_in(&mut self, cx: &mut Context<Self>) {
        let has_who_hands_one = self.reads.hears & self.posts & !self.inline;
        let is_opening = self.write_gate() == Some(Gate::Opening);
        let room = self.room.as_ref();
        let room = room.filter(|room| self.records.has_heard_of(&room.id));
        let Some(room) = room.filter(|_| has_who_hands_one & !is_opening) else {
            return;
        };
        let (channel, thread) = (room.id.clone(), self.alone());
        let at = crate::place::in_thread(&channel, thread);
        if self.handed_in.asked_at.as_ref() == Some(&at) {
            return;
        }
        let next = NextText {
            at: at.clone(),
            after: self.handed_in.ended.clone(),
        };
        let asked = cx.host().ask::<FrameAsk>(FrameAsking {
            kind: NEXT_TEXT.to_owned(),
            body: frame::encode(&next),
        });
        let target = Target::Post { channel, thread };
        self.handed_in.asked_at = Some(at);
        self.handed_in.asking = Some(cx.land(asked, move |view, answered, cx| {
            let text = answered.ok().and_then(|body| frame::decode(&body));
            if let Some(text) = text {
                view.is_handed(&target, text, cx);
            }
        }));
    }

    fn is_handed(&mut self, target: &Target, text: HandedText, cx: &mut Context<Self>) {
        let HandedIn { waits, ended, .. } = &self.handed_in;
        if [waits, ended]
            .into_iter()
            .flatten()
            .any(|id| *id == text.id)
        {
            return;
        }
        self.handed_in.waits = Some(text.id.clone());
        self.take_in(target, vec![Incoming::Written(text)], cx);
    }

    /// Takes the text of `of` that `target`'s draft still has off it, for a newer one is there.
    pub(super) fn takes_off_the_text_of(
        &mut self,
        target: &Target,
        of: &str,
        cx: &mut Context<Self>,
    ) {
        let draft = self.drafts.get(&target.key());
        let older: Vec<u64> = draft.map_or_else(Vec::new, |draft| {
            let files = draft.attachments.iter();
            let older = files.filter(|file| file.handed.as_deref() == Some(of));
            older.map(|file| file.id).collect()
        });
        for id in older {
            self.remove_file(target, id, cx);
        }
    }

    /// The text `id` is on the draft, or the draft says why not: the next one may be asked for.
    pub(super) fn end_handed_in(&mut self, id: &str, cx: &mut Context<Self>) {
        self.handed_in.waits = None;
        self.handed_in.ended = Some(id.to_owned());
        self.handed_in.asked_at = None;
        cx.notify();
    }
}
