//! A voice: what the microphone hears into a draft, kept as one of its files with how loud and how
//! long it was in the file's own meta, and the one voice of the conversation being heard.
use std::collections::BTreeMap;

use conversations_contract::message::Attachment;
use serde::{Deserialize, Serialize};
use view::prelude::*;
use view::{Level, MicHandle, Playback, Taken};

use crate::attach::{FileKey, Unread};
use crate::composer::{Attaching, Draft, Send, Target, Upload, attachments};
use crate::{Conversation, words};

pub(crate) const NAME: &str = "Voice message.ogg";
const LEVELS: &str = "sound.levels";
const MS: &str = "sound.ms";
const LEVELS_KEPT: usize = 88;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voice {
    pub levels: Vec<u8>,
    pub ms: u64,
}

/// How loud it was from the bar before to `until_ms` of the recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Bar {
    pub(crate) until_ms: u64,
    pub(crate) level: u8,
}

impl From<Level> for Bar {
    fn from(told: Level) -> Self {
        Self {
            until_ms: told.at_ms,
            level: (told.loudest.clamp(0., 1.) * f32::from(u8::MAX)).round() as u8,
        }
    }
}

impl Voice {
    fn said(heard: &[Bar], ms: u64) -> Self {
        let many = heard.len().clamp(1, LEVELS_KEPT) as u64;
        let mut levels = vec![0; many as usize];
        let mut from = 0;
        for bar in heard {
            let stands_for = from..bar.until_ms;
            let middles = (0..many).map(|at| (2 * at + 1) * ms / (2 * many));
            let its_own = ((from + bar.until_ms) / 2 * many / ms).min(many - 1);
            let mut raised = |at: u64| {
                let level = &mut levels[at as usize];
                *level = bar.level.max(*level);
            };
            raised(its_own);
            let over = (0..many).zip(middles);
            over.filter(|(_, middle)| stands_for.contains(middle))
                .for_each(|(at, _)| raised(at));
            from = bar.until_ms;
        }
        Self { levels, ms }
    }

    pub(crate) fn in_meta(meta: &BTreeMap<String, String>) -> Option<Self> {
        let ms = meta.get(MS)?.parse().ok().filter(|ms| *ms > 0)?;
        let levels = design::unhex(meta.get(LEVELS)?)?;
        (!levels.is_empty()).then_some(Self { levels, ms })
    }

    pub(crate) fn meta(&self) -> [(String, String); 2] {
        [
            (MS.to_owned(), self.ms.to_string()),
            (LEVELS.to_owned(), abi::hex(&self.levels)),
        ]
    }

    pub(crate) fn bars(&self, many: usize) -> Vec<u8> {
        resampled(&self.levels, many)
    }
}

fn resampled(levels: &[u8], many: usize) -> Vec<u8> {
    let held = levels.len();
    let loudest = |at: usize| {
        let from = at * held / many;
        let to = ((at + 1) * held).div_ceil(many).min(held);
        let within = levels.get(from..to).unwrap_or_default();
        within.iter().copied().max().unwrap_or_default()
    };
    (0..many).map(loudest).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Saying {
    pub(crate) into: Target,
    pub(crate) stage: Stage,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stage {
    Opening,
    Recording(Vec<Bar>),
    Ending(Vec<Bar>),
    Refused(Refusal),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub(crate) why: String,
    pub(crate) opens_settings: bool,
}

impl Refusal {
    fn of(state: &MediaState) -> Option<Self> {
        let told = |otherwise: &str| match state.detail.is_empty() {
            true => otherwise.to_owned(),
            false => state.detail.clone(),
        };
        let why = match state.status {
            MediaStatus::Starting | MediaStatus::Live => return None,
            MediaStatus::Denied if state.opens_settings => words::MICROPHONE_OFF.to_owned(),
            MediaStatus::Denied => told(words::MICROPHONE_OFF),
            MediaStatus::Busy => words::MICROPHONE_BUSY.to_owned(),
            MediaStatus::NoDevice => words::NO_MICROPHONE.to_owned(),
            MediaStatus::Gone => told(words::MICROPHONE_GONE),
            MediaStatus::Failed | MediaStatus::Unsupported => told(words::MICROPHONE_FAILED),
        };
        Some(Self {
            why,
            opens_settings: state.status == MediaStatus::Denied && state.opens_settings,
        })
    }
}

impl Saying {
    fn holds_the_microphone(&self) -> bool {
        !matches!(self.stage, Stage::Refused(_))
    }
}

/// The newest saying's number and its microphone, and the voice being heard.
#[derive(Default)]
pub(crate) struct Voices {
    pub(crate) said: u64,
    pub(crate) mic: MicHandle,
    pub(crate) listening: Option<Listening>,
}

pub(crate) struct Listening {
    pub(crate) key: FileKey,
    pub(crate) file: VideoFile,
    pub(crate) paused: bool,
    pub(crate) heard: Heard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    Waiting,
    Going(u64),
    Held(u64),
}

impl Heard {
    pub(crate) fn at(self) -> u64 {
        match self {
            Self::Waiting => 0,
            Self::Going(at) | Self::Held(at) => at,
        }
    }
}

pub(crate) enum Carried<'a> {
    Known(&'a Voice),
    Reading,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Seen {
    known: bool,
    can_listen: bool,
    listened: Option<(bool, Heard)>,
    refused: Option<String>,
}

impl Draft {
    pub(crate) fn sends_a_voice(&self) -> bool {
        let stage = self.saying.as_ref().map(|saying| &saying.stage);
        self.queued.is_none() && matches!(stage, Some(Stage::Recording(_) | Stage::Ending(_)))
    }

    pub(crate) fn is_said_into(&self) -> bool {
        let saying = self.saying.as_ref();
        saying.is_some_and(Saying::holds_the_microphone)
    }

    pub(crate) fn give_back_what_waits(&mut self) {
        let words = self.queued.take().map(|(send, _)| send);
        if let Some(send) = words.filter(Send::says_something) {
            self.failed(send);
        }
    }

    fn end_the_take(&mut self, mic: &MicHandle) {
        let Some(saying) = &mut self.saying else {
            return;
        };
        if let Stage::Recording(levels) = &mut saying.stage {
            saying.stage = Stage::Ending(std::mem::take(levels));
            mic.keep();
        }
    }
}

impl Conversation {
    pub(crate) fn offers_voices(&self, target: &Target) -> bool {
        let posts = matches!(target, Target::Post { .. });
        posts && self.host_keeps_voices && !self.sealed(target.channel())
    }

    pub(crate) fn takes_voices(&self, target: &Target) -> bool {
        self.offers_voices(target) && self.unsealed(target.channel())
    }

    pub(crate) fn microphone_is_held(&self) -> bool {
        self.drafts.values().any(Draft::is_said_into)
    }

    fn said_into(&mut self, said: u64) -> Option<&mut Draft> {
        let is_the_newest = said == self.voices.said;
        (self.drafts.values_mut()).find(|draft| is_the_newest && draft.is_said_into())
    }

    pub(crate) fn say_a_voice(&mut self, target: Target, cx: &mut Context<Self>) {
        let may = self.takes_voices(&target) && !self.microphone_is_held();
        let Some(draft) = self.drafts.get_mut(&target.key()).filter(|_| may) else {
            return;
        };
        draft.saying = Some(Saying {
            into: target,
            stage: Stage::Opening,
        });
        self.voices.said += 1;
        self.voices.mic = MicHandle::new();
        self.voices.mic.take();
        self.silence();
        cx.notify();
    }

    pub(crate) fn stop_saying(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(draft) = self.drafts.get_mut(key) {
            draft.end_the_take(&self.voices.mic);
        }
        cx.notify();
    }

    pub(crate) fn unsay(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(draft) = self.drafts.get_mut(key) {
            draft.saying = None;
            draft.give_back_what_waits();
        }
        cx.notify();
    }

    pub(crate) fn settle_voices(&mut self, shown: &[String]) {
        let mic = &self.voices.mic;
        let left = (self.drafts.iter_mut()).filter(|(key, _)| !shown.contains(key));
        for (_, draft) in left {
            draft.picked = None;
            draft.end_the_take(mic);
            draft.saying = (draft.saying.take())
                .filter(|saying| matches!(saying.stage, Stage::Recording(_) | Stage::Ending(_)));
        }
    }

    pub(crate) fn send_what_is_said(&mut self, target: Target, send: Send, cx: &mut Context<Self>) {
        let Some(draft) = self.drafts.get_mut(&target.key()) else {
            return;
        };
        if draft.sends_a_voice() {
            draft.queued = Some((send, target));
            draft.end_the_take(&self.voices.mic);
            return cx.notify();
        }
        if draft.queued.is_none() {
            draft.saying = None;
        }
        self.post_now(target, send, cx);
    }

    pub(crate) fn voice_level(&mut self, said: u64, level: Level, cx: &mut Context<Self>) {
        let saying = self.said_into(said).and_then(|draft| draft.saying.as_mut());
        if let Some(Saying {
            stage: Stage::Recording(levels),
            ..
        }) = saying
        {
            levels.push(level.into());
            cx.notify();
        }
    }

    pub(crate) fn microphone_told(
        &mut self,
        said: u64,
        state: &MediaState,
        cx: &mut Context<Self>,
    ) {
        let Some(saying) = self.said_into(said).and_then(|draft| draft.saying.as_mut()) else {
            return;
        };
        let records = state.playback == Playback::Recording;
        let trouble = Refusal::of(state);
        let still_opening = trouble.is_none() && state.taken.is_none();
        match (&saying.stage, records) {
            (Stage::Opening, true) => {
                saying.stage = Stage::Recording(Vec::new());
                cx.notify();
            }
            (Stage::Opening, false) if still_opening => {}
            (Stage::Refused(_), _) | (_, true) => {}
            (_, false) => self.take_ended(said, state.taken.as_ref(), trouble, cx),
        }
    }

    fn take_ended(
        &mut self,
        said: u64,
        taken: Option<&Taken>,
        trouble: Option<Refusal>,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let Some(draft) = self.said_into(said) else {
            return;
        };
        let Some(Saying { into, stage }) = draft.saying.take() else {
            return;
        };
        let Some(taken) = taken else {
            match trouble {
                Some(refusal) => {
                    let stage = Stage::Refused(refusal);
                    draft.saying = Some(Saying { into, stage });
                }
                None => draft.note = words::NOTHING_HEARD.to_owned(),
            }
            return draft.give_back_what_waits();
        };
        if let Some(refusal) = trouble.filter(|_| draft.queued.is_none()) {
            draft.note = refusal.why;
        }
        let levels = match &stage {
            Stage::Recording(levels) | Stage::Ending(levels) => levels.as_slice(),
            Stage::Opening | Stage::Refused(_) => &[],
        };
        let voice = Voice::said(levels, taken.ms.max(1));
        let file = Picked {
            name: NAME.to_owned(),
            ..taken.file.clone()
        };
        self.take_in(&into, vec![(file, Some(voice))], cx);
    }

    pub(crate) fn post_what_waited(&mut self, key: &str, cx: &mut Context<Self>) {
        let draft = self.drafts.get_mut(key);
        let waited = draft.filter(|draft| draft.saying.is_none());
        if let Some((send, target)) = waited.and_then(|draft| draft.queued.take()) {
            self.post_now(target, send, cx);
        }
    }

    pub(crate) fn put_again(&mut self, target: &Target, id: u64, cx: &mut Context<Self>) {
        let draft = self.drafts.get_mut(&target.key());
        let file = draft.and_then(|draft| draft.file_mut(id));
        let Some(file) = file.filter(|file| file.can_go_again()) else {
            return;
        };
        let Some(handle) = file.file else {
            return;
        };
        file.upload = Upload::Putting { sent: 0 };
        let size = file.size;
        self.put(target, id, handle, size, cx);
        self.advance(target, cx);
        cx.notify();
    }

    pub(crate) fn carried_voice(&self, file: &Attachment) -> Option<Carried<'_>> {
        if !self.host_plays_voices {
            return None;
        }
        let key = (file.path.clone(), file.snapshot);
        if let Some(shown) = self.shown_files.get(&key) {
            return shown.voice.as_ref().map(Carried::Known);
        }
        if let Some(voice) = self.voice_on_its_way(file) {
            return Some(Carried::Known(voice));
        }
        let unread = self.unread_files.get(&key).map(|(_, unread)| *unread);
        let reads = matches!(unread, None | Some(Unread::Reading));
        (reads && file.name == NAME).then_some(Carried::Reading)
    }

    pub(crate) fn voice_in<'a>(&'a self, file: &'a Attaching) -> Option<&'a Voice> {
        let as_sent = || {
            let landed = file.landed()?;
            let key = (landed.path.clone(), landed.snapshot);
            self.shown_files.get(&key)?.voice.as_ref()
        };
        file.voice.as_ref().or_else(as_sent)
    }

    fn voice_on_its_way(&self, file: &Attachment) -> Option<&Voice> {
        if !attachments::is_on_its_way(file) {
            return None;
        }
        let posts = self.drafts.values().flat_map(|draft| &draft.waiting);
        let mut voices = posts.flat_map(|post| {
            let key = post.target.key();
            (post.files.iter()).map(move |file| (attachments::on_its_way(&key, file), &file.voice))
        });
        let (_, voice) = voices.find(|(its, _)| its.path == file.path)?;
        voice.as_ref()
    }

    pub(crate) fn voice_seen(&self, file: &Attachment) -> Option<Seen> {
        let carried = self.carried_voice(file)?;
        Some(Seen {
            known: matches!(carried, Carried::Known(_)),
            can_listen: self.can_listen(file),
            listened: self.listened(file),
            refused: self.voice_refused(file).map(str::to_owned),
        })
    }

    pub(crate) fn can_listen(&self, file: &Attachment) -> bool {
        let shown = self.shown_files.get(&(file.path.clone(), file.snapshot));
        let held = shown.is_some_and(|shown| shown.chunks.is_some());
        held && self.host_plays_voices && !self.microphone_is_held()
    }

    pub(crate) fn listened(&self, file: &Attachment) -> Option<(bool, Heard)> {
        let listening = self.voices.listening.as_ref();
        listening
            .filter(|listening| listening.key.0 == file.path && listening.key.1 == file.snapshot)
            .map(|listening| (listening.paused, listening.heard))
    }

    pub(crate) fn voice_refused(&self, file: &Attachment) -> Option<&str> {
        let (key, why) = self.sound_refused.as_ref()?;
        (key.0 == file.path && key.1 == file.snapshot).then_some(why.as_str())
    }

    pub(crate) fn silence(&mut self) {
        self.playing = None;
        self.watching = None;
        self.voices.listening = None;
    }

    pub(crate) fn listen(&mut self, file: &Attachment, cx: &mut Context<Self>) {
        cx.notify();
        let key = (file.path.clone(), file.snapshot);
        let listening = self.voices.listening.as_mut();
        if let Some(listening) = listening.filter(|listening| listening.key == key) {
            listening.paused = !listening.paused;
            if let (false, Heard::Held(at)) = (listening.paused, listening.heard) {
                listening.heard = Heard::Going(at);
            }
            return;
        }
        let shown = self.shown_files.get(&key);
        let Some(blobs) = shown.and_then(|shown| shown.chunks.clone()) else {
            return;
        };
        self.silence();
        self.sound_refused = None;
        self.voices.listening = Some(Listening {
            key,
            file: VideoFile {
                name: file.name.clone(),
                lengths: files_contract::chunk_lengths(file.size, blobs.len()),
                blobs,
            },
            paused: false,
            heard: Heard::Waiting,
        });
    }

    pub(crate) fn voice_told(&mut self, key: &FileKey, state: &MediaState, cx: &mut Context<Self>) {
        let listening = self.voices.listening.as_mut();
        let Some(listening) = listening.filter(|listening| listening.key == *key) else {
            return;
        };
        let refused = match &state.status {
            MediaStatus::Starting => return,
            MediaStatus::Live => {
                listening.heard = match listening.paused {
                    true => Heard::Held(state.at_ms),
                    false => Heard::Going(state.at_ms),
                };
                return cx.notify();
            }
            MediaStatus::Gone => None,
            _ => Some(match state.detail.is_empty() {
                true => words::VOICE_FAILED.to_owned(),
                false => state.detail.clone(),
            }),
        };
        self.voices.listening = None;
        self.sound_refused = refused.map(|why| (key.clone(), why));
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
