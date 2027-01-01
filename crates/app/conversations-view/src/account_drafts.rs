//! What is begun here and not sent, for every device of its writer: a row a composer that
//! conversations keeps, sealed by the key those devices share. It goes up as the words rest or are
//! left, and what another device kept is taken in before anything is written over it.
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use borsh::{BorshDeserialize, BorshSerialize};
use conversations_contract::{Contract, DraftWrite, KeptDraft, Op, ask::KeptDrafts};
use files_sealed::settings::envelope::Keys;
use files_sealed::settings::{Row, Unopened};
use view::methods::{HostRandom, Submit, Submitted};
use view::prelude::*;
use view::{Standing, store};

use crate::Conversation;
use crate::composer::{Attaching, Draft, Target};

mod merged;
mod said;
use said::{Said, Stood, Words};

const KNOWN: &str = "account-drafts/";

type Name = [u8; 32];

#[derive(Default)]
pub(crate) struct AccountDrafts {
    seed: Option<[u8; 32]>,
    drawing: Option<Task<()>>,
    followed: BTreeMap<String, Followed>,
}

#[derive(Default)]
struct Followed {
    by: Option<Rc<Keys>>,
    names: Vec<Name>,
    stands: Option<Standing>,
    rows: Option<Vec<Option<KeptDraft>>>,
    newest: Option<Newest>,
    others: Vec<(Name, u64)>,
    known: Option<Known>,
    reading: Option<Task<()>>,
    telling: Option<Task<()>>,
    refused: Option<Words>,
    at_the_last_block: Option<Words>,
    heard: Option<Words>,
}

#[derive(Clone, Default)]
struct Newest {
    row: Option<(Name, KeptDraft)>,
    said: Said,
}

#[derive(Default)]
struct Known {
    taken: Newest,
    stood: Stood,
    told: Option<Told>,
    is_kept: bool,
}

struct Told {
    row: (Name, Vec<u8>),
    said: Said,
    fate: Fate,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fate {
    Unheard,
    Out { until: u64 },
    Overtaken,
    Refused,
}

#[derive(BorshSerialize, BorshDeserialize)]
struct Kept {
    taken: Option<(Name, KeptDraft)>,
    told: Option<(Name, Vec<u8>)>,
}

impl Newest {
    fn of(keys: &Keys, row: Option<(Name, KeptDraft)>) -> Option<Self> {
        let said = match &row {
            Some((name, kept)) => opened(keys, *name, &kept.sealed)?,
            None => Said::default(),
        };
        Some(Self { row, said })
    }
}

impl Known {
    fn of(keys: &Keys, kept: Kept) -> Self {
        let told = kept.told.and_then(|row| {
            let said = opened(keys, row.0, &row.1)?;
            let fate = Fate::Unheard;
            Some(Told { row, said, fate })
        });
        let row = kept.taken;
        let said = (row.as_ref()).and_then(|(name, row)| opened(keys, *name, &row.sealed));
        let taken = Newest {
            said: said.unwrap_or_default(),
            row,
        };
        Self {
            taken,
            stood: Stood::default(),
            told,
            is_kept: true,
        }
    }

    fn read_after(self, before: Option<Self>) -> Self {
        let of_this_row = before.filter(|before| before.taken.row == self.taken.row);
        let stood = of_this_row.map(|before| before.stood).unwrap_or_default();
        Self { stood, ..self }
    }

    fn kept(&self) -> Option<Kept> {
        let told = self.told.as_ref();
        let says_nothing = self.taken.said.words.is_empty() & told.is_none();
        (!says_nothing).then(|| Kept {
            taken: self.taken.row.clone(),
            told: told.map(|told| told.row.clone()),
        })
    }

    fn is_told_in(&self, newest: &Newest, device: &str) -> bool {
        self.told.as_ref().is_some_and(|told| {
            let is_it = newest.said.writes_of(device) == told.said.writes_of(device);
            is_it | (newest.said.words == told.said.words)
        })
    }

    fn to_tell(&self, device: &str, here: &Words) -> Said {
        let told = self.told.as_ref();
        match told.filter(|told| told.fate == Fate::Unheard) {
            Some(told) => told.said.clone(),
            None => self.taken.said.goes_on(device, here.clone()),
        }
    }

    fn waits(&self) -> bool {
        let told = self.told.as_ref();
        told.is_some_and(|told| matches!(told.fate, Fate::Out { .. } | Fate::Overtaken))
    }

    fn passed(&mut self, height: u64) {
        let is_over = |told: &&mut Told| matches!(told.fate, Fate::Out { until } if until < height);
        if let Some(told) = self.told.as_mut().filter(is_over) {
            told.fate = Fate::Unheard;
        }
    }
}

impl Followed {
    fn read_rows(&mut self, keys: Option<&Keys>) {
        self.newest = None;
        let Some(keys) = keys else {
            self.by = None;
            return;
        };
        let Some(rows) = &self.rows else {
            return;
        };
        let named = self.names.iter().copied().zip(rows.iter().cloned());
        let mut kept: Vec<(Name, KeptDraft)> =
            named.filter_map(|(name, row)| Some((name, row?))).collect();
        kept.sort_by_key(|(_, row)| row.at);
        let newest = kept.pop();
        self.others = kept.iter().map(|(name, row)| (*name, row.at)).collect();
        self.newest = Newest::of(keys, newest);
    }

    fn stands_to_what_is_known(&self) -> Option<Ordering> {
        let known = self.known.as_ref().filter(|_| self.reading.is_none())?;
        let taken = known.taken.row.as_ref();
        let taken = taken.filter(|(name, _)| self.names.contains(name));
        let newest = self.newest.as_ref()?.row.as_ref();
        Some(
            newest
                .map(|(_, row)| row.at)
                .cmp(&taken.map(|(_, row)| row.at)),
        )
    }

    fn moved(&self) -> bool {
        self.stands_to_what_is_known() == Some(Ordering::Greater)
    }

    fn stands_here(&mut self, here: &Words) {
        if let Some(known) = &mut self.known {
            known.stood.takes(here);
        }
        self.heard.take_if(|heard| heard != here);
    }

    fn is_heard(&self, here: &Words) -> bool {
        self.heard.as_ref() == Some(here)
    }

    fn grown_from(&self, device: &str) -> Option<Words> {
        let (newest, known) = (self.newest.as_ref()?, self.known.as_ref()?);
        let told = known.told.as_ref();
        let own = told.filter(|_| known.is_told_in(newest, device));
        let has_stood = known.stood.holds(&newest.said.words);
        let grown_from = match own {
            Some(told) => &told.said,
            None if has_stood => &newest.said,
            None => &known.taken.said,
        };
        Some(grown_from.words.clone())
    }

    fn owes(&self, here: &Words) -> bool {
        let is_of_what_stands = self.stands_to_what_is_known() == Some(Ordering::Equal);
        let Some(known) = self.known.as_ref().filter(|_| is_of_what_stands) else {
            return false;
        };
        let is_free = self.telling.is_none() & !known.waits() & known.is_kept;
        let is_new = *here != known.taken.said.words;
        is_free & is_new & (self.refused.as_ref() != Some(here))
    }

    fn is_at_rest(&self) -> bool {
        let known = self.known.as_ref();
        let is_known = known.is_none_or(|known| known.is_kept & !known.waits());
        self.telling.is_none() & !self.moved() & is_known
    }
}

fn opened(keys: &Keys, id: Name, sealed: &[u8]) -> Option<Said> {
    let sealed = sealed.to_vec();
    match keys.open_row(&Row { id, sealed }) {
        Ok(said) => serde_json::from_slice(&said).ok(),
        Err(Unopened::Foreign) => Some(Said::default()),
        Err(Unopened::Newer) => None,
    }
}

fn kept_under(key: &str) -> String {
    format!("{KNOWN}{}", abi::hex(key.as_bytes()))
}

impl Draft {
    fn to_share(&self) -> Option<Words> {
        let is_between = !self.field.cleared().is_empty() | self.is_said_into();
        if is_between {
            return None;
        }
        let files = self.attachments.iter().filter(|file| !file.sent);
        let words = Words {
            text: self.field.text(),
            tokens: self.field.tokens(),
            quote: self.quote.clone(),
            to_channel: self.to_channel,
            message_id: self.message_id.clone(),
            files: files.filter_map(Attaching::to_share).collect(),
            only_sealed: self.only_sealed,
        };
        Some(words.alone())
    }

    /// The files that leave it, for the host to let go of what it holds for them.
    fn goes_on_with(&mut self, words: Words) -> Vec<Attaching> {
        self.only_sealed |= words.only_sealed;
        self.says(words.text, words.tokens);
        self.quote = words.quote;
        self.quote_preview = None;
        self.to_channel = words.to_channel;
        let is_shared = |file: &mut Attaching| !file.sent && file.outlasts_its_view();
        let mut shared: Vec<Attaching> = self.attachments.extract_if(.., is_shared).collect();
        let is_filing = self.minting || !self.attachments.is_empty();
        if !is_filing {
            self.message_id = words.message_id;
        }
        for file in words.files {
            let is_it = |had: &Attaching| had.upload == file.upload;
            let had = shared.iter().position(is_it).map(|at| shared.remove(at));
            self.attached += 1;
            let id = self.attached;
            self.attachments.push(Attaching {
                id,
                ..had.unwrap_or(file)
            });
        }
        shared
    }
}

impl Attaching {
    fn to_share(&self) -> Option<Self> {
        self.outlasts_its_view().then(|| Self {
            id: 0,
            name: self.name.clone(),
            original: self.original.clone(),
            size: self.size,
            content_type: self.content_type.clone(),
            upload: self.upload.clone(),
            open: None,
            file: None,
            sent: false,
            stopped: None,
            photo: None,
            voice: self.voice.clone(),
            again: self.again.clone(),
            sealing: self.sealing.clone(),
            handed: self.handed.clone(),
        })
    }
}

impl Conversation {
    fn composers_drawn(&self) -> Vec<String> {
        let Some(room) = &self.room else {
            return Vec::new();
        };
        let post = |thread| {
            let channel = room.id.clone();
            Target::Post { channel, thread }.key()
        };
        match self.alone() {
            Some(root) => vec![post(Some(root))],
            None => {
                let threads = room.threads.roots().map(Some);
                [None].into_iter().chain(threads).map(post).collect()
            }
        }
    }

    fn words_in(&self, key: &str) -> Option<Words> {
        if self.records.is_elsewhere(key) {
            return None;
        }
        let Some(draft) = self.drafts.get(key) else {
            let is_read = self.records.has_read(Target::channel_in(key));
            return is_read.then(Words::default);
        };
        let is_moving = (draft.record.as_deref()).is_some_and(|label| self.records.reads(label));
        let is_read = self.records.has_read(&draft.place_under(key)) & !is_moving;
        is_read.then(|| draft.to_share())?
    }

    fn notes_what_stands(&mut self, key: &str) {
        let here = self.words_in(key);
        let draft = self.account_drafts.followed.get_mut(key);
        if let (Some(here), Some(draft)) = (here, draft) {
            draft.stands_here(&here);
        }
    }

    fn is_heard(&self, key: &str) -> bool {
        let draft = self.account_drafts.followed.get(key);
        let here = self.words_in(key);
        draft
            .zip(here)
            .is_some_and(|(draft, here)| draft.is_heard(&here))
    }

    pub(crate) fn hears_words(&mut self, key: &str, cx: &mut Context<Self>) {
        let here = self.drafts.get(key).and_then(|draft| draft.to_share());
        let Some(draft) = self.account_drafts.followed.get_mut(key) else {
            return;
        };
        draft.heard = here;
        self.read_known(key, cx);
    }

    pub(crate) fn hears_what_is_known(&mut self, label: &str, cx: &mut Context<Self>) {
        let mut followed = self.account_drafts.followed.keys();
        let key = followed.find(|key| kept_under(key) == label).cloned();
        if let Some(key) = key.filter(|key| self.is_heard(key)) {
            self.read_known(&key, cx);
        }
    }

    pub(crate) fn row_taken(&self, key: &str) -> Option<String> {
        let known = self.account_drafts.followed.get(key)?.known.as_ref()?;
        let (name, row) = known.taken.row.as_ref()?;
        let is_as_taken = self.words_in(key)? == known.taken.said.words;
        is_as_taken.then(|| format!("row-{}-{}", row.at, abi::hex(name)))
    }

    pub(crate) fn settle_account_drafts(&mut self, cx: &mut Context<Self>) {
        let Some(keys) = self.shared.row_keys() else {
            return;
        };
        self.draw_a_seed(cx);
        let drawn = self.composers_drawn();
        let followed = self.account_drafts.followed.keys();
        let followed: BTreeSet<String> = followed.chain(&drawn).cloned().collect();
        for key in &followed {
            self.follow_draft(key, &keys, cx);
        }
        let mut has_taken_in = false;
        for key in &followed {
            self.notes_what_stands(key);
            let is_left = !self.reads.visible | !drawn.contains(key);
            let is_anothers = is_left & self.is_heard(key);
            has_taken_in |= !is_anothers && self.take_in_kept(key, is_left, cx);
        }
        if has_taken_in {
            return self.settle_kept_drafts(cx);
        }
        let mut due = Vec::new();
        for key in followed {
            self.keep_known(&key, cx);
            let Some(words) = self.words_in(&key) else {
                continue;
            };
            let is_left = !self.reads.visible | !drawn.contains(&key);
            let Some(draft) = self.account_drafts.followed.get(&key) else {
                continue;
            };
            let is_due = draft.owes(&words) & !draft.is_heard(&words);
            let goes_up = is_due & (is_left | words.is_empty());
            let is_done = !drawn.contains(&key) & !is_due & draft.is_at_rest();
            if goes_up {
                due.push((key, words));
            } else if is_done {
                self.account_drafts.followed.remove(&key);
            }
        }
        self.tell(&keys, due, cx);
    }

    pub(crate) fn drafts_ticked(&mut self, height: u64, cx: &mut Context<Self>) {
        let Some(keys) = self.shared.row_keys() else {
            return;
        };
        let drawn = self.composers_drawn();
        let followed: Vec<String> = self.account_drafts.followed.keys().cloned().collect();
        let mut rested = Vec::new();
        for key in followed {
            let words = self.words_in(&key);
            let is_left = !self.reads.visible | !drawn.contains(&key);
            let is_anothers = is_left & self.is_heard(&key);
            let Some(draft) = self.account_drafts.followed.get_mut(&key) else {
                continue;
            };
            if let Some(known) = &mut draft.known {
                known.passed(height);
            }
            let stood = words.is_some() & (draft.at_the_last_block == words);
            draft.at_the_last_block = words;
            if stood & !is_anothers {
                rested.push(key);
            }
        }
        let mut has_taken_in = false;
        for key in &rested {
            has_taken_in |= self.take_in_kept(key, true, cx);
        }
        if has_taken_in {
            self.settle_kept_drafts(cx);
        }
        let mut due = Vec::new();
        for key in rested {
            self.keep_known(&key, cx);
            let Some(words) = self.words_in(&key) else {
                continue;
            };
            let draft = self.account_drafts.followed.get(&key);
            if draft.is_some_and(|draft| draft.owes(&words)) {
                due.push((key, words));
            }
        }
        self.tell(&keys, due, cx);
    }

    pub(crate) fn tell_refused_drafts_again(&mut self) {
        for draft in self.account_drafts.followed.values_mut() {
            draft.refused = None;
        }
    }

    fn draw_a_seed(&mut self, cx: &mut Context<Self>) {
        let drafts = &mut self.account_drafts;
        let has_one = drafts.seed.is_some() | drafts.drawing.is_some();
        if has_one {
            return;
        }
        let drawing = cx.host().ask::<HostRandom>(32);
        drafts.drawing = Some(cx.land(drawing, |chat, drawn, cx| {
            chat.account_drafts.drawing = None;
            match drawn.map(<[u8; 32]>::try_from) {
                Ok(Ok(seed)) => {
                    chat.account_drafts.seed = Some(seed);
                    chat.settle_account_drafts(cx);
                }
                Ok(Err(_)) => {}
                Err(refusal) => cx.log_refused("a seed to seal drafts by", &refusal),
            }
        }));
    }

    fn follow_draft(&mut self, key: &str, keys: &Rc<Keys>, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        let draft = (self.account_drafts.followed)
            .entry(key.to_owned())
            .or_default();
        let is_named = (draft.by.as_ref()).is_some_and(|by| Rc::ptr_eq(by, keys));
        if !is_named {
            draft.by = Some(keys.clone());
            self.name_draft(key, account, keys, cx);
        }
        let Some(draft) = self.account_drafts.followed.get(key) else {
            return;
        };
        let is_known = draft.known.is_some() | draft.reading.is_some();
        if !is_known {
            self.read_known(key, cx);
        }
    }

    fn name_draft(&mut self, key: &str, account: u64, keys: &Keys, cx: &mut Context<Self>) {
        let names = match keys.row_names(key.as_bytes()) {
            Ok(names) => names,
            Err(refusal) => return cx.log_refused("naming a draft", &refusal),
        };
        let Some(draft) = self.account_drafts.followed.get_mut(key) else {
            return;
        };
        if draft.names != names {
            let asked = KeptDrafts {
                account,
                places: names.clone(),
            };
            let of = key.to_owned();
            draft.names = names;
            draft.rows = None;
            draft.stands = Some(cx.watch(asked, move |chat: &mut Self, rows, cx| {
                chat.rows_moved(&of, rows, cx);
            }));
        }
        draft.read_rows(Some(keys));
    }

    fn read_known(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(draft) = self.account_drafts.followed.get_mut(key) else {
            return;
        };
        let kept = store::get::<Kept>(&cx.host(), &kept_under(key));
        let of = key.to_owned();
        draft.reading = Some(cx.land(kept, move |chat: &mut Self, kept, cx| {
            let keys = chat.shared.row_keys();
            let Some(draft) = chat.account_drafts.followed.get_mut(&of) else {
                return;
            };
            draft.reading = None;
            match (kept, keys) {
                (Ok(kept), Some(keys)) => {
                    let before = draft.known.take();
                    draft.known = Some(match kept {
                        Some(kept) => Known::of(&keys, kept).read_after(before),
                        None => before.unwrap_or_else(|| Known {
                            is_kept: true,
                            ..Known::default()
                        }),
                    });
                    chat.settle_account_drafts(cx);
                }
                (Ok(_), None) => {}
                (Err(refusal), _) => cx.log_refused("what is known of a draft", &refusal),
            }
        }));
    }

    fn rows_moved(
        &mut self,
        key: &str,
        rows: Result<Vec<Option<KeptDraft>>, Error>,
        cx: &mut Context<Self>,
    ) {
        let keys = self.shared.row_keys();
        let Some(draft) = self.account_drafts.followed.get_mut(key) else {
            return;
        };
        match rows {
            Ok(rows) => {
                draft.rows = Some(rows);
                draft.refused = None;
                draft.read_rows(keys.as_deref());
                self.settle_account_drafts(cx);
            }
            Err(refusal) => cx.log_refused("the account's drafts", &refusal),
        }
    }

    fn take_in_kept(&mut self, key: &str, is_at_rest: bool, cx: &mut Context<Self>) -> bool {
        let Some(here) = self.words_in(key) else {
            return false;
        };
        let device = self.session.signer.clone();
        let Some(draft) = self.account_drafts.followed.get_mut(key) else {
            return false;
        };
        let is_news = draft.moved() & draft.telling.is_none();
        if !is_news {
            return false;
        }
        let (Some(newest), Some(base)) = (draft.newest.clone(), draft.grown_from(&device)) else {
            return false;
        };
        let account = newest.said.words.clone();
        let moved_here = here != base;
        let moved_there = (account != base) & (here != account);
        let stands = match (moved_here, moved_there) {
            (false, _) => account,
            (true, false) => here.clone(),
            (true, true) if is_at_rest => Words::merged(&base, account, here.clone()),
            (true, true) => return false,
        };
        draft.known = Some(Known {
            taken: newest,
            stood: Stood::default(),
            told: None,
            is_kept: false,
        });
        draft.refused = None;
        let moves_here = stands != here;
        if moves_here {
            let left = self.drafts.entry(key, cx).goes_on_with(stands);
            for file in left {
                crate::attach::release(file.file, cx);
            }
        } else {
            self.keep_known(key, cx);
        }
        moves_here
    }

    fn keep_known(&mut self, key: &str, cx: &mut Context<Self>) {
        let here = self.drafts.get(key);
        let is_recorded = here.is_none_or(|draft| {
            draft.is_recorded
                | draft
                    .to_share()
                    .is_some_and(|words| draft.record.is_none() & words.is_empty())
        });
        let draft = self.account_drafts.followed.get_mut(key);
        let known = draft.and_then(|draft| draft.known.as_mut());
        let Some(known) = known.filter(|known| is_recorded & !known.is_kept) else {
            return;
        };
        known.is_kept = true;
        store::set(&cx.host(), &kept_under(key), known.kept().as_ref());
    }

    fn tell(&mut self, keys: &Rc<Keys>, due: Vec<(String, Words)>, cx: &mut Context<Self>) {
        if due.is_empty() | keys.is_shared_with_the_gone() {
            return;
        }
        let Some(seed) = self.account_drafts.seed.take() else {
            return self.draw_a_seed(cx);
        };
        let device = self.session.signer.clone();
        let mut said = Vec::new();
        for (key, words) in due {
            let draft = self.account_drafts.followed.get(&key);
            let Some(known) = draft.and_then(|draft| draft.known.as_ref()) else {
                continue;
            };
            let telling = known.to_tell(&device, &words);
            said.push((key, telling));
        }
        let contents = said.iter().map(|(key, said)| {
            let said = serde_json::to_vec(said).unwrap_or_default();
            (key.clone().into_bytes(), said)
        });
        let rows = match keys.seal_rows(seed, contents) {
            Ok(rows) => rows,
            Err(refusal) => return cx.log_refused("sealing a draft", &refusal),
        };
        for ((key, said), row) in said.into_iter().zip(rows) {
            self.tell_one(key, said, row, cx);
        }
        self.draw_a_seed(cx);
    }

    fn tell_one(&mut self, key: String, said: Said, row: Row, cx: &mut Context<Self>) {
        let Some(draft) = self.account_drafts.followed.get_mut(&key) else {
            return;
        };
        let (Some(newest), Some(known)) = (&draft.newest, &mut draft.known) else {
            return;
        };
        let standing = newest.row.iter().map(|(name, row)| (*name, row.at));
        let standing: Vec<(Name, u64)> = standing.chain(draft.others.iter().copied()).collect();
        let over = standing.iter().find(|(name, _)| *name == row.id);
        let mut drafts = vec![DraftWrite {
            place: row.id,
            over: over.map(|(_, at)| *at),
            sealed: Some(row.sealed.clone()),
        }];
        let under_older_keys = standing.iter().filter(|(name, _)| *name != row.id);
        drafts.extend(under_older_keys.map(|(place, at)| DraftWrite {
            place: *place,
            over: Some(*at),
            sealed: None,
        }));
        let asked = said.clone();
        known.told = Some(Told {
            row: (row.id, row.sealed),
            said,
            fate: Fate::Unheard,
        });
        store::set(&cx.host(), &kept_under(&key), known.kept().as_ref());
        let telling = (cx.host().unfelt()).ask::<Submit<Contract>>(Op::KeepDrafts { drafts });
        let of = key.clone();
        let telling = cx.land(telling, move |chat: &mut Self, told, cx| {
            let Some(draft) = chat.account_drafts.followed.get_mut(&of) else {
                return;
            };
            draft.telling = None;
            let (fate, refusal) = match told {
                Ok(Submitted::Applied { until, .. } | Submitted::InDoubt { until, .. }) => {
                    (Fate::Out { until }, None)
                }
                Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => {
                    match refusal.code == program::code::STALE {
                        true => (Fate::Overtaken, None),
                        false => (Fate::Refused, Some(refusal)),
                    }
                }
            };
            let told = draft.known.as_mut().and_then(|known| known.told.as_mut());
            if let Some(told) = told.filter(|told| told.said == asked) {
                told.fate = fate;
            }
            if let Some(refusal) = refusal {
                draft.refused = Some(asked.words);
                cx.log_refused("telling the account of a draft", &refusal);
            }
            chat.settle_account_drafts(cx);
        });
        if let Some(draft) = self.account_drafts.followed.get_mut(&key) {
            draft.telling = Some(telling);
        }
    }
}
