//! A sealed message as conversations holds it (one paragraph saying it is sealed), opened by the
//! embedder that seals the place (`frame::SEALED_OPEN`), and a post handed to the embedder that
//! sends the place's posts (`frame::POST`): a sealed place's, or one `Given::posts` names.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::frame::{POST, PostAsk, Posted, SEALED_OPEN, SealedOpen, SealedOpened};
use conversations_contract::{Block, MsgRow, Op};
use view::methods::{FrameAsk, FrameAsking};
use view::prelude::*;

use crate::Conversation;
use crate::compose::Sent;
use crate::stamped::Stamped;
use crate::words;

/// One place's sealed rows its embedder opened, the seqs asked, and those not opened yet.
#[derive(Default)]
pub(crate) struct Opened {
    place: String,
    pub(crate) rows: Stamped<BTreeMap<u64, Vec<Block>>>,
    asked: BTreeSet<u64>,
    // the seqs the embedder could not open at seal revision `later_at`: asked again once `given`,
    // the embedder's `Given::seal`, moves past it
    later: BTreeSet<u64>,
    later_at: u64,
    pub(crate) given: u64,
}

pub(crate) fn sealed_row(row: &MsgRow) -> bool {
    let holds_only_the_seal = matches!(
        row.blocks.as_slice(),
        [block] if *block == Block::paragraph(conversations_contract::SEALED)
    );
    !row.deleted && holds_only_the_seal
}

pub(crate) async fn post_by_embedder(host: &Host, op: Op) -> Sent {
    let Op::Post {
        at,
        message_id,
        blocks,
        in_timeline,
    } = op
    else {
        return crate::compose::submit(host, op).await;
    };
    let post = PostAsk {
        at,
        message_id,
        blocks,
        in_timeline,
    };
    let asking = FrameAsking {
        kind: POST.to_owned(),
        body: conversations_contract::frame::encode(&post),
    };
    let answered = host.ask::<FrameAsk>(asking).await;
    let posted = answered
        .ok()
        .and_then(|body| conversations_contract::frame::decode::<Posted>(&body));
    match posted {
        Some(Posted::Taken) => Sent::Landed,
        Some(Posted::Refused(said)) => Sent::Refused(said),
        None => Sent::Refused(words::HANDED_UNSENT.to_owned()),
    }
}

impl Conversation {
    pub(crate) fn sealed(&self, place: &str) -> bool {
        let room = self.room.as_ref().filter(|room| room.id == place);
        let sealed = room.and_then(|room| room.sealed.ready());
        sealed.is_some_and(|sealed| *sealed)
    }

    pub(crate) fn seals_here(&self, place: &str) -> bool {
        self.reads.hears && self.sealed(place)
    }

    pub(crate) fn posts_by_embedder(&self, place: &str) -> bool {
        self.posts || self.sealed(place)
    }

    pub(crate) fn opened_row(&self, row: &MsgRow) -> MsgRow {
        let opened = sealed_row(row)
            .then(|| self.opened.rows.get(&row.seq))
            .flatten();
        match opened {
            Some(blocks) => MsgRow {
                blocks: blocks.clone(),
                ..row.clone()
            },
            None => row.clone(),
        }
    }

    pub(crate) fn settle_sealed(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else {
            return;
        };
        let place = room.id.clone();
        if !self.seals_here(&place) {
            return;
        }
        if self.opened.place != place {
            self.opened = Opened {
                place: place.clone(),
                given: self.opened.given,
                ..Opened::default()
            };
        }
        if self.opened.later_at != self.opened.given {
            let later = std::mem::take(&mut self.opened.later);
            self.opened.asked.retain(|seq| !later.contains(seq));
        }
        let seqs: BTreeSet<u64> = (self.panes().into_iter())
            .flat_map(|pane| self.shown(pane))
            .filter(|row| sealed_row(row))
            .map(|row| row.seq)
            .filter(|seq| !self.opened.asked.contains(seq))
            .collect();
        if seqs.is_empty() {
            return;
        }
        self.opened.asked.extend(seqs.iter().copied());
        let seal_at = self.opened.given;
        let seqs: Vec<u64> = seqs.into_iter().collect();
        let ask = SealedOpen {
            at: crate::place::address(&place),
            seqs: seqs.clone(),
        };
        let asking = FrameAsking {
            kind: SEALED_OPEN.to_owned(),
            body: conversations_contract::frame::encode(&ask),
        };
        let answer = cx.host().ask::<FrameAsk>(asking);
        cx.land(answer, move |chat, answered, cx| {
            let opened = answered
                .ok()
                .and_then(|body| conversations_contract::frame::decode::<SealedOpened>(&body));
            let unopened = || SealedOpened {
                rows: seqs.iter().map(|seq| (*seq, None)).collect(),
            };
            chat.sealed_opened(place, seal_at, opened.unwrap_or_else(unopened), cx)
        })
        .detach();
    }

    fn sealed_opened(
        &mut self,
        place: String,
        seal_at: u64,
        opened: SealedOpened,
        cx: &mut Context<Self>,
    ) {
        if self.opened.place != place {
            return;
        }
        for (seq, blocks) in opened.rows {
            match blocks {
                Some(blocks) => {
                    self.opened.rows.insert(seq, blocks);
                }
                None => {
                    self.opened.later.insert(seq);
                }
            }
        }
        self.opened.later_at = seal_at;
        cx.notify();
    }
}
