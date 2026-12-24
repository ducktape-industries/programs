//! What is begun here and not sent, for every device of its writer: a row a composer that
//! conversations keeps, sealed by the key those devices share. It goes up as the words rest or are
//! left, and what another device kept is taken in before anything is written over it.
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

mod said;
use said::{Said, Words};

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
}

#[derive(Clone, Default)]
struct Newest {
    row: Option<(Name, KeptDraft)>,
    said: Said,
}

#[derive(Default)]
struct Known {
    taken: Newest,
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
    Refused,
}

#[derive(BorshSerialize, BorshDeserialize)]
struct Kept {
    taken: Option<(Name, KeptDraft)>,
    told: Option<(Name, Vec<u8>)>,
}

impl Newest {
    fn at(&self) -> Option<u64> {
        self.row.as_ref().map(|(_, row)| row.at)
    }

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
            told,
            is_kept: true,
        }
    }

    fn kept(&self) -> Option<Kept> {
        let told = self.told.as_ref();
        let says_nothing = self.taken.said.words.is_empty() & told.is_none();
        (!says_nothing).then(|| Kept {
            taken: self.taken.row.clone(),
            told: told.map(|told| told.row.clone()),
        })
    }

    fn last_here(&self, newest: &Newest, device: &str) -> &Words {
        let is_in = |told: &&Told| {
            let grew_from_it = newest.said.writes_of(device) >= told.said.writes_of(device);
            let says_the_same = newest.said.words == told.said.words;
            says_the_same | (grew_from_it & (told.fate != Fate::Refused))
        };
        match self.told.as_ref().filter(is_in) {
            Some(told) => &told.said.words,
            None => &self.taken.said.words,
        }
    }

    fn waits(&self) -> bool {
        let told = self.told.as_ref();
        told.is_some_and(|told| matches!(told.fate, Fate::Out { .. }))
    }

    fn passed(&mut self, height: u64) {
        let is_over = |told: &&mut Told| matches!(told.fate, Fate::Out { until } if until < height);
        if let Some(told) = self.told.as_mut().filter(is_over) {
            told.fate = Fate::Refused;
        }
    }
}

impl Followed {
    fn read_rows(&mut self, keys: Option<&Keys>) {
        self.newest = None;
        let (Some(rows), Some(keys)) = (&self.rows, keys) else {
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

    fn moved(&self) -> bool {
        let (Some(newest), Some(known)) = (&self.newest, &self.known) else {
            return false;
        };
        newest.at() != known.taken.at()
    }

    fn owes(&self, here: &Words) -> bool {
        let Some(known) = self.known.as_ref().filter(|_| self.newest.is_some()) else {
            return false;
        };
        let is_free = self.telling.is_none() & !known.waits() & known.is_kept;
        let is_new = *here != known.taken.said.words;
        is_free & !self.moved() & is_new & (self.refused.as_ref() != Some(here))
    }

    fn is_at_rest(&self, here: &Words) -> bool {
        self.telling.is_none() & !self.moved() & !self.owes(here)
            && self
                .known
                .as_ref()
                .is_none_or(|known| known.is_kept & !known.waits())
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
        let is_between = !self.cleared.is_empty() | self.is_said_into();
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
            filed: self.filed.clone(),
            files: files.filter_map(Attaching::to_share).collect(),
        };
        Some(words.alone())
    }

    fn goes_on_with(&mut self, words: Words) {
        self.says(words.text, words.tokens);
        self.quote = words.quote;
        self.quote_preview = None;
        self.to_channel = words.to_channel;
        self.attachments
            .retain(|file| file.sent || file.landed().is_none());
        let is_filing = self.minting || !self.attachments.is_empty();
        if !is_filing {
            self.message_id = words.message_id;
            self.filed = words.filed;
        }
        for file in words.files {
            self.attached += 1;
            let id = self.attached;
            self.attachments.push(Attaching { id, ..file });
        }
    }
}

impl Attaching {
    fn to_share(&self) -> Option<Self> {
        self.landed()?;
        Some(Self {
            id: 0,
            name: self.name.clone(),
            original: self.original.clone(),
            size: self.size,
            content_type: self.content_type.clone(),
            upload: self.upload.clone(),
            file: None,
            sent: false,
            stopped: None,
            photo: None,
            voice: self.voice.clone(),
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
                let threads = room.threads.keys().map(|root| Some(*root));
                [None].into_iter().chain(threads).map(post).collect()
            }
        }
    }

    fn words_in(&self, key: &str) -> Option<Words> {
        let Some(draft) = self.drafts.get(key) else {
            let is_read = self.records.has_read(Target::channel_in(key));
            return is_read.then(Words::default);
        };
        (self.records.has_read(&draft.place_under(key))).then(|| draft.to_share())?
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
            let is_left = !self.reads.visible | !drawn.contains(key);
            has_taken_in |= self.take_in_kept(key, is_left, cx);
        }
        if has_taken_in {
            cx.notify();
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
            let goes_up = draft.owes(&words) & (is_left | words.is_empty());
            let is_done = !drawn.contains(&key) & draft.is_at_rest(&words);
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
        let followed: Vec<String> = self.account_drafts.followed.keys().cloned().collect();
        let mut rested = Vec::new();
        for key in followed {
            let words = self.words_in(&key);
            let Some(draft) = self.account_drafts.followed.get_mut(&key) else {
                continue;
            };
            if let Some(known) = &mut draft.known {
                known.passed(height);
            }
            let stood = words.is_some() & (draft.at_the_last_block == words);
            draft.at_the_last_block = words;
            if stood {
                rested.push(key);
            }
        }
        let mut has_taken_in = false;
        for key in &rested {
            has_taken_in |= self.take_in_kept(key, true, cx);
        }
        if has_taken_in {
            cx.notify();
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
        self.read_known(key, cx);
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
        let is_known = draft.known.is_some() | draft.reading.is_some();
        if is_known {
            return;
        }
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
                    let known = kept.map(|kept| Known::of(&keys, kept));
                    draft.known = Some(known.unwrap_or_else(|| Known {
                        is_kept: true,
                        ..Known::default()
                    }));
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
        let (Some(newest), Some(known)) = (&draft.newest, &mut draft.known) else {
            return false;
        };
        if !is_news {
            return false;
        }
        let account = &newest.said.words;
        let last = known.last_here(newest, &device);
        let moved_here = here != *last;
        let moved_there = (account != last) & (here != *account);
        let stands = match (moved_here, moved_there) {
            (false, _) => account.clone(),
            (true, false) => here.clone(),
            (true, true) if is_at_rest => account.clone().joined_with(here.clone()),
            (true, true) => return false,
        };
        *known = Known {
            taken: newest.clone(),
            told: None,
            is_kept: false,
        };
        draft.refused = None;
        let moves_here = stands != here;
        if moves_here {
            let draft = self.drafts.entry(key.to_owned()).or_default();
            draft.goes_on_with(stands);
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
            said.push((key, known.taken.said.goes_on(&device, words)));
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
        let words = said.words.clone();
        known.told = Some(Told {
            row: (row.id, row.sealed),
            said,
            fate: Fate::Unheard,
        });
        store::set(&cx.host(), &kept_under(&key), known.kept().as_ref());
        let telling = cx.host().ask::<Submit<Contract>>(Op::KeepDrafts { drafts });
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
                    (Fate::Refused, Some(refusal))
                }
            };
            if let Some(told) = draft.known.as_mut().and_then(|known| known.told.as_mut()) {
                told.fate = fate;
            }
            if let Some(refusal) = refusal {
                draft.refused = Some(words);
                if refusal.code != program::code::STALE {
                    cx.log_refused("telling the account of a draft", &refusal);
                }
            }
            chat.settle_account_drafts(cx);
        });
        if let Some(draft) = self.account_drafts.followed.get_mut(&key) {
            draft.telling = Some(telling);
        }
    }
}
