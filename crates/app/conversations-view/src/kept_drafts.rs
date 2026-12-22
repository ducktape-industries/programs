//! Drafts of a place not known to be open to all: their words stay out of the view's snapshot, which
//! the device writes as it is, and lie sealed in the device's store instead, one record a place that
//! has such a draft, read once and written as they change. A refused read is asked again when its
//! place next opens, a refused write then or with the next words.
use std::collections::{BTreeMap, BTreeSet};

use serde::Serializer;
use serde::ser::SerializeMap;
use view::prelude::*;

use crate::Conversation;
use crate::composer::{Draft, Target};
use crate::seals::Seal;

#[derive(Default)]
pub(crate) struct Records {
    open: Option<String>,
    by_place: BTreeMap<String, Record>,
}

#[derive(Default)]
struct Record {
    read: Read,
    writing: Option<Vec<u8>>,
    kept: Vec<u8>,
    refused: Option<Vec<u8>>,
}

#[derive(Default, PartialEq, Eq)]
enum Read {
    #[default]
    Unasked,
    Asked,
    Refused,
    Done,
}

impl Record {
    fn is_settled(&self) -> bool {
        (self.read == Read::Done) & self.writing.is_none()
    }

    fn holds_nothing(&self) -> bool {
        (self.read != Read::Asked) & self.writing.is_none() & self.kept.is_empty()
    }
}

impl Records {
    fn at(&mut self, place: Option<&String>) {
        if self.open.as_ref() == place {
            return;
        }
        self.open = place.cloned();
        let Some(record) = place.and_then(|place| self.by_place.get_mut(place)) else {
            return;
        };
        record.refused = None;
        if record.read == Read::Refused {
            record.read = Read::Unasked;
        }
    }
}

fn is_kept_apart(key: &str, draft: &Draft) -> bool {
    !draft.open_to_all & !crate::compose::spent(key, draft)
}

pub(crate) fn in_the_snapshot<S: Serializer>(
    drafts: &BTreeMap<String, Draft>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut map = serializer.serialize_map(None)?;
    for (key, draft) in drafts.iter().filter(|(_, draft)| draft.open_to_all) {
        map.serialize_entry(key, draft)?;
    }
    map.end()
}

fn label(place: &str) -> String {
    format!("sealed-drafts/{}", abi::hex(place.as_bytes()))
}

impl Conversation {
    pub(crate) fn settle_kept_drafts(&mut self, cx: &mut Context<Self>) {
        let open = self.room.as_ref().map(|room| room.id.clone());
        if let Some(place) = &open {
            self.mark_drafts_of(place);
        }
        self.records.at(open.as_ref());
        let mut wanted: BTreeSet<String> = (self.drafts.iter())
            .filter(|(key, draft)| is_kept_apart(key, draft))
            .map(|(key, draft)| draft.place_under(key))
            .collect();
        wanted.extend(open);
        let records = &mut self.records.by_place;
        records.retain(|place, record| wanted.contains(place) || !record.holds_nothing());
        for place in wanted {
            let record = self.records.by_place.entry(place.clone()).or_default();
            if record.read == Read::Unasked {
                record.read = Read::Asked;
                self.read_kept_drafts(place, cx);
            }
        }
        let settled: Vec<String> = (self.records.by_place.iter())
            .filter(|(_, record)| record.is_settled())
            .map(|(place, _)| place.clone())
            .collect();
        for place in settled {
            self.keep_drafts(place, cx);
        }
    }

    fn mark_drafts_of(&mut self, place: &str) {
        let seal = self.seal(place);
        let here = self.drafts.iter_mut();
        for (_, draft) in here.filter(|(key, _)| Target::is_under(key, place)) {
            draft.place = Some(place.to_owned());
            match seal {
                Seal::Open => draft.open_to_all = true,
                Seal::Sealed => draft.open_to_all = false,
                Seal::Unknown => {}
            }
        }
    }

    fn keep_drafts(&mut self, place: String, cx: &mut Context<Self>) {
        let words = self.words_to_keep(&place);
        let Some(record) = self.records.by_place.get_mut(&place) else {
            return;
        };
        let is_answered = (words == record.kept) | (record.refused.as_ref() == Some(&words));
        if is_answered {
            return;
        }
        record.writing = Some(words.clone());
        let host = cx.host();
        let label = label(&place);
        let written = async move {
            match words.is_empty() {
                true => host.ask::<view::methods::StoreSet>((label, None)).await,
                false => files_sealed::keep_sealed(&host, &label, &words).await,
            }
        };
        cx.land(written, move |chat, written, cx| {
            if let Some(record) = chat.records.by_place.get_mut(&place) {
                let words = record.writing.take().unwrap_or_default();
                match written {
                    Ok(()) => {
                        record.kept = words;
                        record.refused = None;
                    }
                    Err(refusal) => {
                        record.refused = Some(words);
                        cx.log_refused("keeping a draft of a sealed conversation", &refusal);
                    }
                }
            }
            chat.settle_kept_drafts(cx);
        })
        .detach();
    }

    fn words_to_keep(&self, place: &str) -> Vec<u8> {
        let kept: BTreeMap<&String, &Draft> = (self.drafts.iter())
            .filter(|(key, draft)| is_kept_apart(key, draft))
            .filter(|(key, draft)| draft.place_under(key) == place)
            .collect();
        match kept.is_empty() {
            true => Vec::new(),
            false => serde_json::to_vec(&kept).unwrap_or_default(),
        }
    }

    fn read_kept_drafts(&mut self, place: String, cx: &mut Context<Self>) {
        let host = cx.host();
        let label = label(&place);
        let read = async move { files_sealed::kept_sealed(&host, &label).await };
        cx.land(read, move |chat, read, cx| {
            let Some(record) = chat.records.by_place.get_mut(&place) else {
                return;
            };
            let kept = match read {
                Ok(kept) => kept.unwrap_or_default(),
                Err(refusal) => {
                    record.read = Read::Refused;
                    return cx.log_refused("the kept drafts of a conversation", &refusal);
                }
            };
            let drafts: BTreeMap<String, Draft> = serde_json::from_slice(&kept).unwrap_or_default();
            record.read = Read::Done;
            record.kept = kept;
            for (key, mut draft) in drafts {
                let written = chat.drafts.get(&key);
                let is_written = written.is_some_and(|now| !crate::compose::spent(&key, now));
                if !is_written {
                    let field = &draft.field;
                    let (text, tokens, marks) = (field.text(), field.tokens(), field.marks());
                    draft.field.reset_with(text, tokens, marks);
                    draft.adopt_in_flight();
                    chat.drafts.insert(key, draft);
                }
            }
            chat.project(cx);
            chat.check_deliveries(cx);
            chat.settle_kept_drafts(cx);
        })
        .detach();
    }
}
