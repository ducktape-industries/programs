//! Every draft with something unsent, kept in the device's store for as long as it has: one record a
//! draft, written as its words change and taken up by the next pane that opens its place. Where the
//! place is not known to be open to all the record lies sealed, and the view's snapshot has no word.
use std::cell::Ref;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use view::methods::{self, StoreChanges, StoreSet};
use view::prelude::*;
use view::wire::TextRange;

use crate::compose::{says_nothing, spent};
use crate::composer::{Draft, Target, Upload};
use crate::delivery::{Outbox, Stage};
use crate::seals::Seal;
use crate::{Conversation, Mode};

const PLAIN: &str = "drafts/";
const SEALED: &str = "sealed-drafts/";

#[derive(Default)]
pub(crate) struct Records {
    open: Option<String>,
    naming: BTreeSet<String>,
    by_label: BTreeMap<String, Record>,
    reading: BTreeMap<String, Task<()>>,
    read: BTreeSet<String>,
}

#[derive(Default)]
struct Record {
    kept: Option<Vec<u8>>,
    writing: Option<Writing>,
    refused: Option<Vec<u8>>,
}

struct Writing {
    words: Vec<u8>,
    _asked: Task<()>,
}

impl Record {
    fn of(kept: Option<Vec<u8>>) -> Self {
        Self {
            kept,
            ..Self::default()
        }
    }

    fn holds(&self, words: &[u8]) -> bool {
        self.writing.is_none() & (self.kept.as_deref() == Some(words))
    }

    fn is_writing(&self, words: &[u8]) -> bool {
        (self.writing.as_ref()).is_some_and(|writing| writing.words == words)
    }
}

impl Records {
    pub(crate) fn ask_again(&mut self) {
        self.open = None;
    }

    pub(crate) fn has_read(&self, place: &str) -> bool {
        self.read.contains(place)
    }

    pub(crate) fn reads(&self, label: &str) -> bool {
        self.reading.contains_key(label)
    }
}

fn under(kind: &str, place: &str) -> String {
    format!("{kind}{}", abi::hex(place.as_bytes()))
}

fn labelled(draft: &Draft, key: &str, id: &str) -> String {
    let kind = if draft.open_to_all { PLAIN } else { SEALED };
    format!("{}/{id}", under(kind, &draft.place_under(key)))
}

fn is_of(place: &str, label: &str) -> bool {
    let within = |kind| label.strip_prefix(&under(kind, place));
    let id = within(PLAIN).or_else(|| within(SEALED));
    id.is_some_and(|id| id.is_empty() | id.starts_with('/'))
}

async fn labels_of(host: &Host, place: &str) -> Result<Vec<String>, Error> {
    let mut labels = Vec::new();
    for kind in [PLAIN, SEALED] {
        let listed = view::store::list(host, &under(kind, place)).await?;
        labels.extend(listed.into_iter().filter(|label| is_of(place, label)));
    }
    Ok(labels)
}

async fn kept_under(host: &Host, label: &str) -> Result<Option<Vec<u8>>, Error> {
    let kept = view::store::get::<Vec<u8>>(host, label).await?;
    let lies_as_it_is = label.starts_with(PLAIN) | kept.is_none();
    if lies_as_it_is {
        return Ok(kept);
    }
    match files_sealed::kept_sealed(host, label).await? {
        Some(words) => Ok(Some(words)),
        None => Err(Error::new("sealed", "the kept draft does not open")),
    }
}

fn words(draft: &Draft) -> Value {
    let mut said = Draft {
        open_to_all: false,
        place: None,
        record: None,
        is_recorded: false,
        ..draft.clone()
    };
    let posted = said.waiting.iter_mut().flat_map(|post| &mut post.files);
    for file in said.attachments.iter_mut().chain(posted) {
        if let Upload::Putting { sent } = &mut file.upload {
            *sent = 0;
        }
    }
    let mut words = serde_json::to_value(&said).unwrap_or_default();
    let caret = serde_json::to_value(TextRange::caret(0)).unwrap_or_default();
    let field = &mut words["field"];
    field["cursor"] = caret;
    field["preedit"] = Value::Null;
    field["generation"] = Value::from(0);
    field["revision"] = Value::from(0);
    words
}

fn drafts_in(words: &[u8]) -> Option<BTreeMap<String, Draft>> {
    serde_json::from_slice(words).ok()
}

impl Conversation {
    fn carriers(&self, label: &str) -> impl Iterator<Item = (&String, Ref<'_, Draft>)> {
        (self.drafts.iter()).filter(move |(_, draft)| draft.record.as_deref() == Some(label))
    }

    fn carried(&self) -> BTreeSet<String> {
        let records = self.drafts.values().map(|draft| draft.record.clone());
        records.flatten().collect()
    }

    fn words_under(&self, label: &str) -> Vec<u8> {
        let said: BTreeMap<&String, Value> = (self.carriers(label))
            .filter(|(key, draft)| !says_nothing(key, draft))
            .map(|(key, draft)| (key, words(&draft)))
            .collect();
        match said.is_empty() {
            true => Vec::new(),
            false => serde_json::to_vec(&said).unwrap_or_default(),
        }
    }

    pub(crate) fn seat_writer(&mut self, before: Option<u64>) {
        let left = self.writer.or(before);
        self.writer = self.session.account.or(left);
        let is_anothers = left.is_some() & (left != self.writer);
        if is_anothers {
            self.menu.take_if(|menu| menu.mode == Mode::Editing);
            self.drafts.clear();
            self.records = Records::default();
            self.account_drafts = Default::default();
        }
    }

    pub(crate) fn follow_records(&mut self, cx: &mut Context<Self>) {
        for label in self.carried() {
            let is_recorded = self.carriers(&label).all(|(_, draft)| draft.is_recorded);
            let record = Record::of(is_recorded.then(|| self.words_under(&label)));
            self.records.by_label.insert(label.clone(), record);
            if is_recorded {
                self.read_record(label, cx);
            }
        }
        cx.follow::<StoreChanges>((), |chat, label, cx| {
            let label = label.unwrap_or_default();
            chat.hears_what_is_known(&label, cx);
            match chat.records.by_label.contains_key(&label) {
                true => chat.read_record(label, cx),
                false => chat.read_new_record(label, cx),
            }
        })
        .detach();
    }

    pub(crate) fn settle_kept_drafts(&mut self, cx: &mut Context<Self>) {
        let open = self.room.as_ref().map(|room| room.id.clone());
        if let Some(place) = &open {
            self.mark_drafts_of(place);
        }
        if self.records.open != open {
            self.records.open.clone_from(&open);
            self.records.naming.clear();
            for record in self.records.by_label.values_mut() {
                record.refused = None;
            }
            if let Some(place) = open {
                self.read_drafts_of(place, cx);
            }
        }
        let unnamed: Vec<String> = (self.drafts.iter())
            .filter(|(key, draft)| draft.record.is_none() & !says_nothing(key, draft))
            .filter(|(key, _)| !self.records.naming.contains(*key))
            .map(|(key, _)| key.clone())
            .collect();
        for key in unnamed {
            match self.row_taken(&key) {
                Some(id) => self.names_record(&key, &id),
                None => self.name_record(key, cx),
            }
        }
        let mut labels = self.carried();
        let records = &mut self.records.by_label;
        records.retain(|label, record| labels.contains(label) | !record.holds(&[]));
        labels.extend(records.keys().cloned());
        for label in labels {
            self.keep_record(label, cx);
        }
        self.settle_account_drafts(cx);
    }

    fn mark_drafts_of(&mut self, place: &str) {
        let seal = self.seal(place);
        let records = &self.records.by_label;
        let was_refused =
            |label: &str| (records.get(label)).is_some_and(|record| record.refused.is_some());
        let here = self.drafts.entities();
        for (_, entity) in here.filter(|(key, _)| Target::is_under(key, place)) {
            let draft = entity.get();
            let label = draft.record.as_deref().unwrap_or_default();
            let is_left = match seal {
                Seal::Open => label.starts_with(SEALED) & was_refused(label),
                Seal::Sealed => label.starts_with(PLAIN),
                Seal::Unknown => false,
            };
            let open_to_all = match seal {
                Seal::Open => true,
                Seal::Sealed => false,
                Seal::Unknown => draft.open_to_all,
            };
            let is_of_the_place = draft.place.as_deref() == Some(place);
            let is_marked = is_of_the_place & (draft.open_to_all == open_to_all) & !is_left;
            drop(draft);
            if is_marked {
                continue;
            }
            let mut draft = entity.as_mut();
            draft.place = Some(place.to_owned());
            draft.open_to_all = open_to_all;
            if is_left {
                draft.record = None;
            }
        }
    }

    fn name_record(&mut self, key: String, cx: &mut Context<Self>) {
        self.records.naming.insert(key.clone());
        let id = cx.host().fresh_id("draft");
        cx.land(id, move |chat, id, cx| {
            let id = match id {
                Ok(id) => id,
                Err(refusal) => return cx.log_refused("a name for a draft's record", &refusal),
            };
            chat.records.naming.remove(&key);
            chat.names_record(&key, &id);
            chat.settle_kept_drafts(cx);
        })
        .detach();
    }

    fn names_record(&mut self, key: &str, id: &str) {
        if let Some(mut draft) = self.drafts.get_mut(key) {
            let label = labelled(&draft, key, id);
            draft.record.get_or_insert(label);
        }
    }

    fn keep_record(&mut self, label: String, cx: &mut Context<Self>) {
        let words = self.words_under(&label);
        let record = self.records.by_label.entry(label.clone()).or_default();
        let is_plain = label.starts_with(PLAIN);
        let is_kept = record.holds(&words);
        let is_asked = is_kept | record.is_writing(&words);
        let is_refused = record.refused.as_ref() == Some(&words);
        let is_due = !is_asked & !is_refused & (is_plain | record.writing.is_none());
        let is_recorded = is_kept | (is_plain & (is_asked | is_due));
        for (_, draft) in self.drafts.entities() {
            let is_carrier = draft.get().record.as_ref() == Some(&label);
            if !is_carrier | (draft.get().is_recorded == is_recorded) {
                continue;
            }
            draft.update(cx, |draft, cx| {
                draft.is_recorded = is_recorded;
                if draft.open_to_all {
                    cx.notify();
                }
            });
        }
        if is_due {
            self.write_record(label, words, cx);
        }
    }

    fn write_record(&mut self, label: String, words: Vec<u8>, cx: &mut Context<Self>) {
        let host = cx.host();
        let (under, asked) = (label.clone(), words.clone());
        let written = async move {
            match (words.is_empty(), under.starts_with(PLAIN)) {
                (true, _) => host.ask::<StoreSet>((under, None)).await,
                (false, true) => {
                    let words = methods::encode(&words);
                    host.ask::<StoreSet>((under, Some(words))).await
                }
                (false, false) => files_sealed::keep_sealed(&host, &under, &words).await,
            }
        };
        let of = label.clone();
        let written = cx.land(written, move |chat, written, cx| {
            if let Some(record) = chat.records.by_label.get_mut(&label) {
                let words = record.writing.take().map(|writing| writing.words);
                match written {
                    Ok(()) => {
                        record.kept = words;
                        record.refused = None;
                    }
                    Err(refusal) => {
                        record.kept = None;
                        record.refused = words;
                        cx.log_refused("keeping a draft", &refusal);
                        cx.notify();
                    }
                }
            }
            chat.settle_kept_drafts(cx);
        });
        self.records.by_label.entry(of).or_default().writing = Some(Writing {
            words: asked,
            _asked: written,
        });
    }

    fn read_drafts_of(&mut self, place: String, cx: &mut Context<Self>) {
        self.records.read.remove(&place);
        let host = cx.host();
        let of = place.clone();
        let read = async move {
            let mut kept = Vec::new();
            for label in labels_of(&host, &of).await? {
                let words = kept_under(&host, &label).await;
                kept.push((label, words));
            }
            Ok::<_, Error>(kept)
        };
        let of = place.clone();
        let read = cx.land(read, move |chat, read, cx| {
            chat.records.reading.remove(&place);
            let kept = match read {
                Ok(kept) => kept,
                Err(refusal) => {
                    return cx.log_refused("the kept drafts of a conversation", &refusal);
                }
            };
            let mut is_taken_up = false;
            let mut is_read = true;
            for (label, words) in kept {
                match words {
                    Ok(Some(words)) => is_taken_up |= chat.take_up(&place, &label, words, cx),
                    Ok(None) => {}
                    Err(refusal) => {
                        is_read = false;
                        cx.log_refused("a kept draft", &refusal);
                    }
                }
            }
            if is_read {
                chat.records.read.insert(place);
            }
            if is_taken_up {
                chat.project(cx);
                chat.check_deliveries(cx);
                chat.hand_on(cx);
            }
            chat.settle_kept_drafts(cx);
        });
        self.records.reading.insert(of, read);
    }

    fn read_new_record(&mut self, label: String, cx: &mut Context<Self>) {
        let place = (self.records.open.clone()).filter(|place| is_of(place, &label));
        let Some(place) = place.filter(|place| self.records.has_read(place)) else {
            return;
        };
        let host = cx.host();
        let under = label.clone();
        let read = async move { kept_under(&host, &under).await };
        let of = label.clone();
        let read = cx.land(read, move |chat, read, cx| {
            chat.records.reading.remove(&label);
            let words = match read {
                Ok(words) => words,
                Err(refusal) => return cx.log_refused("a kept draft", &refusal),
            };
            let said = |words: &Vec<u8>| drafts_in(words).unwrap_or_default();
            let is_going_out =
                |words: &Vec<u8>| said(words).values().any(|draft| draft.is_sending());
            let Some(words) = words.filter(|words| !is_going_out(words)) else {
                return;
            };
            if chat.take_up(&place, &label, words, cx) {
                let heard = chat.carriers(&label).map(|(key, _)| key.clone());
                let heard: Vec<String> = heard.collect();
                for key in heard {
                    chat.hears_words(&key, cx);
                }
                chat.settle_kept_drafts(cx);
            }
        });
        self.records.reading.insert(of, read);
    }

    fn take_up(
        &mut self,
        place: &str,
        label: &str,
        words: Vec<u8>,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_known = self.records.by_label.contains_key(label);
        let Some(said) = drafts_in(&words).filter(|_| !is_known) else {
            return false;
        };
        let is_spent = |key: &String| self.drafts.get(key).is_none_or(|draft| spent(key, &draft));
        let is_free = |key: &String| is_spent(key) & !self.is_editing(key);
        if !said.keys().all(is_free) {
            return false;
        }
        for (key, mut draft) in said {
            draft.waiting.retain(|post| post.stage != Stage::Registered);
            for post in &mut draft.waiting {
                post.is_taken_up = true;
            }
            if spent(&key, &draft) {
                continue;
            }
            draft.place = Some(place.to_owned());
            draft.open_to_all = label.starts_with(PLAIN);
            draft.record = Some(label.to_owned());
            self.becomes(&key, draft, cx);
        }
        let record = Record::of(Some(words));
        self.records.by_label.insert(label.to_owned(), record);
        true
    }

    fn becomes(&mut self, key: &str, said: Draft, cx: &mut Context<Self>) {
        let numbers = said.waiting.iter().filter_map(|post| post.row_number());
        self.delivery_number = numbers.fold(self.delivery_number, u64::max);
        let is_late = self.outbox != Outbox::Unknown;
        let mut draft = self.drafts.entry(key, cx);
        draft.becomes(said);
        if is_late {
            draft.misses_what_the_host_holds();
        }
    }

    fn read_record(&mut self, label: String, cx: &mut Context<Self>) {
        let host = cx.host();
        let under = label.clone();
        let read = async move { kept_under(&host, &under).await };
        let of = label.clone();
        let read = cx.land(read, move |chat, read, cx| {
            chat.records.reading.remove(&label);
            match read {
                Ok(words) => chat.heard_record(&label, words, cx),
                Err(refusal) => cx.log_refused("a kept draft", &refusal),
            }
        });
        self.records.reading.insert(of, read);
    }

    fn heard_record(&mut self, label: &str, words: Option<Vec<u8>>, cx: &mut Context<Self>) {
        let ours = self.words_under(label);
        let record = self.records.by_label.get(label);
        let is_as_it_was = record.is_some_and(|record| record.holds(&ours));
        let is_busy = self.carriers(label).any(|(_, draft)| draft.is_busy());
        let is_news = words.as_ref() != Some(&ours);
        let gives_way = is_as_it_was & !is_busy & !ours.is_empty() & is_news;
        let said = match &words {
            Some(words) => drafts_in(words),
            None => Some(BTreeMap::new()),
        };
        let Some(mut said) = said.filter(|_| gives_way) else {
            return;
        };
        let keys: Vec<String> = self.carriers(label).map(|(key, _)| key.clone()).collect();
        for key in keys {
            if self.is_editing(&key) {
                self.drafts.entry(&key, cx).record = None;
                continue;
            }
            let said = said.remove(&key).filter(|draft| !draft.is_sending());
            let Some(draft) = self.drafts.get(&key) else {
                continue;
            };
            let now = Draft {
                place: draft.place.clone(),
                open_to_all: draft.open_to_all,
                record: said.is_some().then(|| label.to_owned()),
                ..said.unwrap_or_default()
            };
            drop(draft);
            self.becomes(&key, now, cx);
            self.hears_words(&key, cx);
        }
        let is_carried = self.carriers(label).next().is_some();
        self.records.by_label.remove(label);
        if is_carried {
            let record = Record::of(words);
            self.records.by_label.insert(label.to_owned(), record);
        }
        self.project(cx);
        self.settle_kept_drafts(cx);
    }
}
