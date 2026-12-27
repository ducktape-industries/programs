//! A voice: what the microphone hears into a draft, kept as one of its files with how loud and how
//! long it was in the file's own meta, and the one voice of the conversation being heard.
use std::collections::BTreeMap;

use conversations_contract::message::Attachment;
use conversations_contract::{SOUND_LEVELS, SOUND_MS};
use serde::{Deserialize, Serialize};
use view::prelude::*;
use view::{EntityMut, Level, MicHandle, Playback, Taken};

use crate::attach::{FileKey, Incoming, Unread};
use crate::composer::{Attaching, Draft, Send, Target, Upload, attachments};
use crate::{Conversation, words};

pub(crate) const NAME: &str = "Voice message.ogg";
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
        let ms = meta.get(SOUND_MS)?.parse().ok().filter(|ms| *ms > 0)?;
        let levels = design::unhex(meta.get(SOUND_LEVELS)?)?;
        (!levels.is_empty()).then_some(Self { levels, ms })
    }

    pub(crate) fn meta(&self) -> [(String, String); 2] {
        [
            (SOUND_MS.to_owned(), self.ms.to_string()),
            (SOUND_LEVELS.to_owned(), abi::hex(&self.levels)),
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
            MediaStatus::Denied => told(&words::MICROPHONE_OFF),
            MediaStatus::Busy => words::MICROPHONE_BUSY.to_owned(),
            MediaStatus::NoDevice => words::NO_MICROPHONE.to_owned(),
            MediaStatus::Gone => told(&words::MICROPHONE_GONE),
            MediaStatus::Failed | MediaStatus::Unsupported => told(&words::MICROPHONE_FAILED),
        };
        Some(Self {
            why,
            opens_settings: state.status == MediaStatus::Denied && state.opens_settings,
        })
    }
}

impl Saying {
    pub(crate) fn is_refused(&self) -> bool {
        matches!(self.stage, Stage::Refused(_))
    }

    fn holds_the_microphone(&self) -> bool {
        !self.is_refused()
    }
}

/// The newest saying's number and its microphone.
#[derive(Default)]
pub(crate) struct Voices {
    pub(crate) said: u64,
    pub(crate) mic: MicHandle,
    is_held: bool,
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

pub(crate) enum Carried {
    Known(Voice),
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

    fn end_the_take(&mut self, mic: &MicHandle) -> bool {
        let Some(Saying { stage, .. }) = &mut self.saying else {
            return false;
        };
        let Stage::Recording(levels) = stage else {
            return false;
        };
        *stage = Stage::Ending(std::mem::take(levels));
        mic.keep();
        true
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
        self.voices.is_held
    }

    pub(crate) fn settle_microphone(&mut self, cx: &mut Context<Self>) {
        let is_held = self.drafts.values().any(|draft| draft.is_said_into());
        if self.voices.is_held != is_held {
            self.voices.is_held = is_held;
            cx.notify();
        }
    }

    fn said_into(&self, said: u64) -> Option<EntityMut<'_, Draft>> {
        let is_the_newest = said == self.voices.said;
        let mut drafts = self.drafts.entities().map(|(_, draft)| draft);
        let draft = drafts.find(|draft| is_the_newest && draft.get().is_said_into())?;
        Some(draft.as_mut())
    }

    pub(crate) fn say_a_voice(&mut self, target: Target, cx: &mut Context<Self>) {
        let may = self.takes_voices(&target) && !self.microphone_is_held();
        let Some(mut draft) = self.drafts.get_mut(&target.key()).filter(|_| may) else {
            return;
        };
        draft.saying = Some(Saying {
            into: target,
            stage: Stage::Opening,
        });
        drop(draft);
        self.voices.said += 1;
        self.voices.is_held = true;
        self.voices.mic = MicHandle::new();
        self.voices.mic.take();
        self.files_mut().silence();
        cx.notify();
    }

    pub(crate) fn stop_saying(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(mut draft) = self.drafts.get_mut(key)
            && draft.end_the_take(&self.voices.mic)
        {
            cx.notify();
        }
    }

    pub(crate) fn unsay(&self, key: &str) {
        if let Some(mut draft) = self.drafts.get_mut(key) {
            draft.saying = None;
            draft.give_back_what_waits();
        }
    }

    pub(crate) fn settle_voices(&mut self, shown: &[String], cx: &mut Context<Self>) {
        let mic = &self.voices.mic;
        let left = (self.drafts.entities()).filter(|(key, _)| !shown.contains(key));
        for (_, draft) in left {
            let was_taking = draft.update(cx, |draft, _| {
                draft.picked = None;
                let was_taking = draft.end_the_take(mic);
                draft.saying = (draft.saying.take()).filter(|saying| {
                    matches!(saying.stage, Stage::Recording(_) | Stage::Ending(_))
                });
                was_taking
            });
            if was_taking {
                cx.notify();
            }
        }
    }

    pub(crate) fn send_what_is_said(&mut self, target: Target, send: Send, cx: &mut Context<Self>) {
        let Some(mut draft) = self.drafts.get_mut(&target.key()) else {
            return;
        };
        if draft.sends_a_voice() {
            draft.queued = Some((send, target));
            draft.end_the_take(&self.voices.mic);
            cx.notify();
            return;
        }
        if draft.queued.is_none() {
            draft.saying = None;
        }
        drop(draft);
        self.post_now(target, send, cx);
    }

    pub(crate) fn voice_level(&self, said: u64, level: Level) {
        let Some(mut draft) = self.said_into(said) else {
            return;
        };
        if let Some(Saying {
            stage: Stage::Recording(levels),
            ..
        }) = &mut draft.saying
        {
            levels.push(level.into());
        }
    }

    pub(crate) fn microphone_told(
        &mut self,
        said: u64,
        state: &MediaState,
        cx: &mut Context<Self>,
    ) {
        let Some(mut draft) = self.said_into(said) else {
            return;
        };
        let Some(saying) = &mut draft.saying else {
            return;
        };
        let records = state.playback == Playback::Recording;
        let trouble = Refusal::of(state);
        let still_opening = trouble.is_none() && state.taken.is_none();
        let begins = records && matches!(saying.stage, Stage::Opening);
        let goes_on = records || matches!(saying.stage, Stage::Refused(_));
        let is_opening = still_opening && matches!(saying.stage, Stage::Opening);
        if begins {
            saying.stage = Stage::Recording(Vec::new());
            return;
        }
        drop(draft);
        if !goes_on && !is_opening {
            self.take_ended(said, state.taken.as_ref(), trouble, cx);
        }
    }

    fn take_ended(
        &mut self,
        said: u64,
        taken: Option<&Taken>,
        trouble: Option<Refusal>,
        cx: &mut Context<Self>,
    ) {
        let Some(mut draft) = self.said_into(said) else {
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
        drop(draft);
        let levels = match &stage {
            Stage::Recording(levels) | Stage::Ending(levels) => levels.as_slice(),
            Stage::Opening | Stage::Refused(_) => &[],
        };
        let voice = Voice::said(levels, taken.ms.max(1));
        let file = Picked {
            name: NAME.to_owned(),
            ..taken.file.clone()
        };
        self.take_in(&into, vec![Incoming::Held(file, Some(voice))], cx);
    }

    pub(crate) fn post_what_waited(&mut self, key: &str, cx: &mut Context<Self>) {
        let draft = self.drafts.get_mut(key);
        let waited = draft.filter(|draft| draft.saying.is_none());
        let waited = waited.and_then(|mut draft| draft.queued.take());
        if let Some((send, target)) = waited {
            self.post_now(target, send, cx);
        }
    }

    pub(crate) fn put_again(&mut self, target: &Target, id: u64, cx: &mut Context<Self>) {
        let mut draft = self.drafts.get_mut(&target.key());
        let file = draft.as_mut().and_then(|draft| draft.file_mut(id));
        let Some(file) = file.filter(|file| file.can_go_again()) else {
            return;
        };
        let Some(handle) = file.file else {
            return;
        };
        file.upload = Upload::Putting { sent: 0 };
        let size = file.size;
        drop(draft);
        self.put(target, id, handle, size, cx);
        self.advance(target, cx);
    }

    pub(crate) fn carried_voice(&self, file: &Attachment) -> Option<Carried> {
        if !self.host_plays_voices {
            return None;
        }
        let files = self.files();
        if let Some(shown) = files.shown(file) {
            return shown.voice.clone().map(Carried::Known);
        }
        if let Some(voice) = self.voice_on_its_way(file) {
            return Some(Carried::Known(voice));
        }
        let reads = matches!(files.unread(file), None | Some(Unread::Reading));
        (reads && file.name == NAME).then_some(Carried::Reading)
    }

    pub(crate) fn voice_in(&self, file: &Attaching) -> Option<Voice> {
        let as_sent = || {
            let files = self.files();
            files.shown(file.landed()?)?.voice.clone()
        };
        file.voice.clone().or_else(as_sent)
    }

    fn voice_on_its_way(&self, file: &Attachment) -> Option<Voice> {
        if !attachments::is_on_its_way(file) {
            return None;
        }
        let mut drafts = self.drafts.values();
        let voice = drafts.find_map(|draft| {
            let mut files = (draft.waiting.iter()).flat_map(|post| {
                let key = post.target.key();
                (post.files.iter()).map(move |its| (attachments::on_its_way(&key, its).path, its))
            });
            let (_, its) = files.find(|(path, _)| *path == file.path)?;
            Some(its.voice.clone())
        });
        voice.flatten()
    }

    pub(crate) fn voice_seen(&self, file: &Attachment) -> Option<Seen> {
        let carried = self.carried_voice(file)?;
        let files = self.files();
        Some(Seen {
            known: matches!(carried, Carried::Known(_)),
            can_listen: self.can_listen(file),
            listened: files.listened(file),
            refused: files.sound_refused(file).map(str::to_owned),
        })
    }

    pub(crate) fn can_listen(&self, file: &Attachment) -> bool {
        let held = (self.files().shown(file)).is_some_and(|shown| shown.chunks.is_some());
        held && self.host_plays_voices && !self.microphone_is_held()
    }
}

#[cfg(test)]
mod tests;
