//! A notice that a message landed in a part below this place: drawn as a quote of that message
//! under the name the embedder gives the part, and opened where the embedder says when it hears.
use std::collections::BTreeMap;

use conversations::frame::{self, PART_LABEL, PART_OPEN, PartLabel, PartOpen, PartOpened};
use conversations::{Block, MsgRow, Notice};
use view::methods::{FrameAsk, FrameAsking};
use view::prelude::*;

use crate::{Conversation, links};

#[derive(Default)]
pub(crate) struct Parts {
    names: BTreeMap<String, Option<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Landed {
    pub(crate) link: String,
    pub(crate) place: String,
    pub(crate) seq: u64,
}

fn landed(chain: &str, here: &str, notice: &Notice) -> Option<Landed> {
    let link = links::notice_link(chain, notice.link.as_deref()?)?;
    let (place, seq) = links::link_target(chain, &link)?;
    let at = crate::place::address(&place);
    let above = crate::place::address(here);
    let deeper = at.anchor.len() > above.anchor.len();
    let under = at.anchor.starts_with(&above.anchor);
    let below = deeper & under & (at.resource == above.resource) & (seq != 0);
    below.then_some(Landed { link, place, seq })
}

impl Conversation {
    pub(crate) fn landed(&self, notice: &Notice) -> Option<Landed> {
        let here = &self.room.as_ref()?.id;
        landed(&self.session.chain_id, here, notice)
    }

    pub(crate) fn landed_in(&self, block: &Block) -> Option<(String, u64)> {
        let Block::Notice(notice) = block else {
            return None;
        };
        self.landed(notice).map(|landed| (landed.place, landed.seq))
    }

    pub(crate) fn landed_quote(&self, notice: &Notice) -> Option<(Landed, Option<&MsgRow>)> {
        let landed = self.landed(notice)?;
        let row = self.quotes.row(&(landed.place.clone(), landed.seq))?;
        Some((landed, row))
    }

    pub(crate) fn part_name(&self, place: &str) -> Option<&str> {
        self.parts.names.get(place)?.as_deref()
    }

    pub(crate) fn settle_parts(&mut self, cx: &mut Context<Self>) {
        if !self.reads.hears {
            return;
        }
        let mut unasked: Vec<String> = (self.panes().into_iter())
            .flat_map(|pane| self.shown(pane))
            .flat_map(|row| &row.blocks)
            .filter_map(|block| self.landed_in(block))
            .map(|(place, _)| place)
            .filter(|place| !self.parts.names.contains_key(place))
            .collect();
        unasked.sort();
        unasked.dedup();
        for place in unasked {
            self.parts.names.insert(place.clone(), None);
            self.ask_part_name(place, cx);
        }
    }

    fn ask_part_name(&mut self, place: String, cx: &mut Context<Self>) {
        let at = crate::place::address(&place);
        let body = frame::encode(&PartLabel { at });
        let kind = PART_LABEL.to_owned();
        let asked = cx.host().ask::<FrameAsk>(FrameAsking { kind, body });
        cx.land(asked, move |chat, answered, cx| {
            let named = (answered.ok()).and_then(|body| frame::decode::<Option<String>>(&body));
            if let Some(name) = named.flatten() {
                chat.parts.names.insert(place.clone(), Some(name));
                cx.notify();
            }
        })
        .detach();
    }

    pub(crate) fn open_landed(&mut self, landed: Landed, cx: &mut Context<Self>) {
        if !self.reads.hears {
            return self.open_link(landed.link, cx);
        }
        let at = crate::place::address(&landed.place);
        let body = frame::encode(&PartOpen {
            at,
            seq: landed.seq,
        });
        let kind = PART_OPEN.to_owned();
        let asked = cx.host().ask::<FrameAsk>(FrameAsking { kind, body });
        cx.land(asked, move |chat, answered, cx| {
            let opened = (answered.ok())
                .and_then(|body| frame::decode::<PartOpened>(&body))
                .is_some_and(|opened| opened == PartOpened::Opened);
            if !opened {
                chat.open_link(landed.link.clone(), cx);
            }
        })
        .detach();
    }
}
