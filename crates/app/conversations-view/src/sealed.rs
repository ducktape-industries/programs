//! A sealed message as conversations holds it (one paragraph saying it is sealed), opened by the
//! embedder that seals the place (`frame::SEALED_OPEN`), and a post handed to the embedder that
//! seals the place's posts (`frame::POST`): a sealed place's, or one `Given::posts` names. One the
//! embedder has nothing to seal in goes out from here.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Later;
use conversations_contract::frame::{
    HEARD_KEY, HeardKey, POST, PostAsk, Posted, SEALED_OPEN, SealedOpen, SealedOpened,
};
use conversations_contract::{
    Address, Block, KeptFile, MsgRow, Op, Principal, Resource, Restart, SealedFile, Unsealed,
};
use view::as_is;
use view::methods::{FrameAsk, FrameAsking};
use view::prelude::*;
use working_view::{Begun, Key};

use crate::compose::Sent;
use crate::message::Starts;
use crate::words;
use crate::{Conversation, Folded, Pane};
use view::stamped::Stamped;

/// Each place's sealed rows as its embedder answered them, what opens the files they attach by its
/// [`SealedFile::id`], and `given`, the embedder's `Given::seal`.
#[derive(Default)]
pub(crate) struct Opened {
    places: BTreeMap<String, Answers>,
    files: BTreeMap<[u8; 32], SealedFile>,
    pub(crate) given: u64,
}

/// One place's: by seq, the row's words, or none where this device does not open it, and the seal
/// revision each seq was last asked at. A sealed row with no answer is still opening.
#[derive(Default)]
struct Answers {
    rows: Stamped<BTreeMap<u64, Option<Vec<Block>>>>,
    asked: BTreeMap<u64, u64>,
}

impl Answers {
    fn wants(&self, seq: u64, given: u64) -> bool {
        match (self.rows.get(&seq), self.asked.get(&seq)) {
            (Some(Some(_)), _) => false,
            (Some(None), asked) => asked != Some(&given),
            (None, asked) => asked.is_none(),
        }
    }
}

impl Opened {
    pub(crate) fn stamp(&self, place: &str) -> Option<u64> {
        self.places.get(place).map(|answers| answers.rows.stamp())
    }

    fn answer(&self, place: &str, seq: u64) -> Option<Option<&Vec<Block>>> {
        let answer = self.places.get(place)?.rows.get(&seq)?;
        Some(answer.as_ref())
    }

    pub(crate) fn hold(&mut self, place: &str, seq: u64, said: Unsealed) {
        self.takes_files(said.files);
        let answers = self.places.entry(place.to_owned()).or_default();
        answers.rows.insert(seq, Some(said.blocks));
    }

    fn takes_files(&mut self, files: Vec<SealedFile>) {
        self.files
            .extend(files.into_iter().map(|file| (file.id(), file)));
    }

    pub(crate) fn file(&self, id: &[u8; 32]) -> Option<&SealedFile> {
        self.files.get(id)
    }

    pub(crate) fn forget(&mut self) {
        self.places.clear();
        self.files.clear();
    }
}

// What a fold of one pane needs to tell which messages wear a lock.
#[derive(Clone, PartialEq)]
pub(crate) struct Locks {
    is_sealed_here: bool,
    holds_the_newest: bool,
    me: Option<Principal>,
}

impl Locks {
    pub(crate) fn seals(&self, row: &MsgRow) -> bool {
        let is_on_its_way = row.seq == 0;
        row.is_sealed() || (is_on_its_way && self.is_sealed_here)
    }

    pub(crate) fn stands_by(&self, row: &MsgRow) -> bool {
        self.holds_the_newest && row.seq > 0 && self.me.as_ref() == Some(&row.author)
    }
}

const PAGE: u32 = 200;

const UNREAD: Words = crate::sentences::start_of_this_conversation_anew;
const NO_KEY: &str =
    as_is!("whoever shows the conversation opened no key of the reply being written");

async fn starts(host: Host, resource: Resource) -> Result<Starts, Error> {
    let with_an_agent = conversations_contract::ask::AgentWords {
        resource: resource.clone(),
        after: u64::MAX,
        limit: 1,
    };
    let talk = host.query(with_an_agent).await?;
    if let Some(talk) = talk.and_then(|talk| talk.read()) {
        return Ok(Starts {
            sealed: Some(talk.since),
            again: Vec::new(),
        });
    }
    let mut started: Vec<Restart> = Vec::new();
    loop {
        let asked = conversations_contract::ask::Restarts {
            resource: resource.clone(),
            from: started.last().map_or(0, |last| last.generation + 1),
            limit: PAGE,
        };
        let page = host.query(asked).await?;
        let more = page.len() >= PAGE as usize;
        for begun in page {
            let begun = begun.read();
            started.push(begun.ok_or_else(|| view::host::malformed(UNREAD.to_owned()))?);
        }
        if !more {
            let again = started.into_iter().map(|begun| begun.newest).collect();
            return Ok(Starts {
                sealed: None,
                again,
            });
        }
    }
}

pub(crate) async fn post_by_embedder(host: &Host, op: Op, files: Vec<KeptFile>) -> Sent {
    let Op::Post {
        at,
        message_id,
        blocks,
        in_timeline,
    } = op.clone()
    else {
        return crate::compose::submit(host, op).await;
    };
    let post = PostAsk {
        at,
        message_id,
        blocks,
        in_timeline,
        files: Later(files),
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
        Some(Posted::Yours) => crate::compose::submit(host, op).await,
        None => Sent::Refused(words::HANDED_UNSENT.to_owned()),
    }
}

/// The key of an encrypted reply being written `at` a place, opened by the embedder that has the place's.
pub(crate) fn key_of(
    host: &Host,
    at: Address,
    begun: &Begun,
) -> impl Future<Output = Result<Key, Error>> + 'static {
    let ask = HeardKey {
        at,
        begun: conversations_contract::frame::encode(begun),
    };
    let asking = FrameAsking {
        kind: HEARD_KEY.to_owned(),
        body: conversations_contract::frame::encode(&ask),
    };
    let asked = host.ask::<FrameAsk>(asking);
    async move {
        let key = conversations_contract::frame::decode::<Option<Key>>(&asked.await?);
        key.flatten()
            .ok_or_else(|| view::host::malformed(NO_KEY.to_owned()))
    }
}

impl Conversation {
    pub(crate) fn follow_starts(&mut self, place: &str, cx: &mut Context<Self>) {
        let is_sealed = self.sealed(place);
        let Some(room) = &mut self.room else { return };
        let rests = !is_sealed | room.starts_followed.is_some();
        if rests {
            return;
        }
        let resource = crate::place::resource(place);
        let id = room.id.clone();
        room.starts_followed = Some(cx.keep(
            move |_, reading| starts(reading.host(), resource.clone()),
            move |chat, read, cx| {
                let starts = match read {
                    Ok(starts) => starts,
                    Err(refusal) => {
                        return cx.log_refused("where the conversation was sealed", &refusal);
                    }
                };
                let Some(room) = chat.room.as_mut().filter(|room| room.id == id) else {
                    return;
                };
                if room.starts != starts {
                    room.starts = starts;
                    cx.notify();
                }
            },
        ));
    }

    pub(crate) fn posts_by_embedder(&self, place: &str) -> bool {
        self.posts || self.sealed(place)
    }

    /// What a row says: a sealed one its words once they are opened, and none before.
    pub(crate) fn blocks_of<'a>(&'a self, row: &'a MsgRow) -> &'a Vec<Block> {
        let opened = row
            .is_sealed()
            .then(|| self.opened.answer(&self.room_id(), row.seq));
        opened.flatten().flatten().unwrap_or(&row.blocks)
    }

    pub(crate) fn opened_row(&self, row: &MsgRow) -> MsgRow {
        let answer = row
            .is_sealed()
            .then(|| self.opened.answer(&self.room_id(), row.seq))
            .flatten();
        let blocks = match answer {
            Some(Some(words)) => words.clone(),
            Some(None) => vec![Block::paragraph(words::DOES_NOT_OPEN)],
            None => return row.clone(),
        };
        MsgRow {
            blocks,
            ..row.clone()
        }
    }

    pub(crate) fn locks(&self, pane: Pane) -> Locks {
        let holds_the_newest = match pane {
            Pane::Timeline => {
                (self.room.as_ref()).is_some_and(|room| !room.landed && room.filter.is_none())
            }
            Pane::Thread(root) => self.thread(root).is_some(),
        };
        Locks {
            is_sealed_here: self.sealed(&self.room_id()),
            holds_the_newest,
            me: self.me(),
        }
    }

    pub(crate) fn holds_words(&self, seq: u64) -> bool {
        matches!(self.opened.answer(&self.room_id(), seq), Some(Some(_)))
    }

    pub(crate) fn may_open(&self) -> bool {
        self.framing.is_none() || self.reads.hears
    }

    // A sealed row its embedder has not answered: no pane lists it until its words are here, or
    // until it is known not to open.
    pub(crate) fn opening(&self, row: &MsgRow) -> bool {
        self.may_open() && row.is_sealed() && self.opened.answer(&self.room_id(), row.seq).is_none()
    }

    pub(crate) fn opening_older(&self) -> bool {
        let shown = self.shown(Pane::Timeline);
        let oldest = shown.held().find(|row| row.stands());
        oldest.is_some_and(|oldest| self.opening(oldest))
    }

    pub(crate) fn opens_first(&self, pane: Pane) -> bool {
        self.opens_anew(pane, self.drawn(pane).borrow().folded.as_ref())
    }

    // Rows that follow none the pane drew last are drawn at once, as the first ones are: while one
    // of them is opening, the pane is still loading.
    pub(crate) fn opens_anew(&self, pane: Pane, last: Option<&Folded>) -> bool {
        let shown = self.shown(pane);
        let is_opening = shown.held().any(|row| self.opening(row));
        if !is_opening {
            return false;
        }
        let Some(last) = last else { return true };
        let drew: BTreeSet<u64> = (last.rows.iter())
            .map(|row| row.seq)
            .filter(|seq| *seq > 0)
            .collect();
        if drew.is_empty() {
            return !last.stamps.has_read();
        }
        let mut listed = shown.held().filter(|row| !self.opening(row));
        !listed.any(|row| drew.contains(&row.seq))
    }

    pub(crate) fn settle_sealed(&mut self, cx: &mut Context<Self>) {
        if !self.reads.hears {
            return;
        }
        let place = self.room_id();
        let sealed: BTreeSet<u64> = (self.on_screen().iter())
            .flat_map(|shown| shown.held())
            .filter(|row| row.is_sealed())
            .map(|row| row.seq)
            .collect();
        if sealed.is_empty() {
            return;
        }
        let given = self.opened.given;
        let answers = self.opened.places.entry(place.clone()).or_default();
        let seqs: Vec<u64> = (sealed.into_iter())
            .filter(|seq| answers.wants(*seq, given))
            .collect();
        if seqs.is_empty() {
            return;
        }
        answers.asked.extend(seqs.iter().map(|seq| (*seq, given)));
        let ask = SealedOpen {
            at: crate::place::address(&place),
            seqs: seqs.clone(),
        };
        let asking = FrameAsking {
            kind: SEALED_OPEN.to_owned(),
            body: conversations_contract::frame::encode(&ask),
        };
        let reader = self.me();
        let answer = cx.host().ask::<FrameAsk>(asking);
        cx.land(answer, move |chat, answered, cx| {
            if chat.me() != reader {
                return;
            }
            let opened = answered
                .ok()
                .and_then(|body| conversations_contract::frame::decode::<SealedOpened>(&body));
            let mut rows: BTreeMap<u64, Option<Vec<Block>>> =
                seqs.iter().map(|seq| (*seq, None)).collect();
            if let Some(opened) = opened {
                rows.extend(opened.rows);
                chat.opened.takes_files(opened.files.0);
            }
            chat.sealed_opened(&place, rows, cx)
        })
        .detach();
    }

    fn sealed_opened(
        &mut self,
        place: &str,
        opened: BTreeMap<u64, Option<Vec<Block>>>,
        cx: &mut Context<Self>,
    ) {
        let answers = self.opened.places.entry(place.to_owned()).or_default();
        for (seq, blocks) in opened {
            let is_open = matches!(answers.rows.get(&seq), Some(Some(_)));
            if !is_open {
                answers.rows.insert(seq, blocks);
            }
        }
        cx.notify();
    }
}
