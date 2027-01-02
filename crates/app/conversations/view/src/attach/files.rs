//! The files the messages and drafts of a conversation carry, each read once and kept until another
//! account reads, how far each picture that moves has played, and the one sound, video or voice that
//! plays. One entity: a file that is read, or a second of a voice that plays, moves what draws files and
//! nothing else.
use std::cell::Ref;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use conversations_contract::SealedFile;
use conversations_contract::message::Attachment;
use files_trait::BlobId;
use seal::segments;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use view::design::{PlayAct, PlayTold, Played};
use view::file_preview::{Preview, Shows, of_type};
use view::prelude::*;
use view::{Entity, EntityMut};

use super::{
    FileKey, Located, Locked, Origin, Picture, Place, Shown, Tile, Unread, VideoTap, Watching,
    chunks, key_of,
};
use crate::composer::attachments::{Kept, is_on_its_way};
use crate::voice::{Heard, Listening};
use crate::{Conversation, Pane, words};

/// A file's read ended with what it holds.
pub(crate) struct Landed;

impl EventEmitter<Landed> for Files {}

/// A file whose read has not ended with what it holds, and what opens it where its message is sealed.
struct Sought {
    file: Attachment,
    sealed: Option<SealedFile>,
    unread: Unread,
}

#[derive(Clone, PartialEq)]
pub(crate) enum VideoRefusal {
    Viewer,
    Stopped(String),
}

impl VideoRefusal {
    pub(crate) fn why(&self) -> Option<String> {
        match self {
            Self::Viewer => None,
            Self::Stopped(why) => Some(why.clone()),
        }
    }
}

/// New code goes on from the pictures its messages show, so none of them loses its place while its
/// file is read again. What a sealed message attaches is left out: a snapshot lies as it is.
#[derive(Default)]
pub(crate) struct Files {
    /// What the host draws of a file, once it said so: nothing is read before.
    pub(crate) shows: Option<Shows>,
    pub(crate) host_plays_videos: bool,
    pub(crate) host_shrinks_pictures: bool,
    pub(crate) shown: BTreeMap<FileKey, Shown>,
    pub(crate) photos_landed: BTreeMap<FileKey, Arc<Image>>,
    held: BTreeSet<FileKey>,
    unread: BTreeMap<FileKey, Sought>,
    follows: BTreeMap<FileKey, Task<()>>,
    reads: BTreeMap<FileKey, Task<()>>,
    pub(crate) watching: Option<Watching>,
    moving: BTreeMap<FileKey, Played>,
    pub(crate) listening: Option<Listening>,
    pub(crate) sound_refused: Option<(FileKey, String)>,
    pub(crate) watch_refused: BTreeMap<FileKey, VideoRefusal>,
    pub(crate) unplayed: Option<(u64, String)>,
}

#[derive(Serialize, Deserialize)]
struct PictureRead {
    file: FileKey,
    #[serde(with = "view::borsh_bytes")]
    chunks: Vec<[u8; 32]>,
    size: (u32, u32),
}

impl Files {
    fn picture_read(&self, file: &FileKey) -> Option<PictureRead> {
        let shown = self
            .shown
            .get(file)
            .filter(|shown| shown.locked == Locked::No)?;
        Some(PictureRead {
            file: file.clone(),
            chunks: shown.chunks.clone()?,
            size: shown.picture.as_ref()?.size,
        })
    }
}

impl Serialize for Files {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.held.iter().filter_map(|file| self.picture_read(file)))
    }
}

impl<'de> Deserialize<'de> for Files {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let read = Vec::<PictureRead>::deserialize(d)?;
        let held = read.iter().map(|picture| picture.file.clone()).collect();
        let shown = read.into_iter().map(|PictureRead { file, chunks, size }| {
            let blobs = (chunks.iter())
                .map(|chunk| view::pictures::blob_get_id(&BlobId::Sha256(*chunk)))
                .collect();
            let shown = Shown {
                chunks: Some(chunks),
                picture: Some(Picture { blobs, size }),
                ..Shown::default()
            };
            (file, shown)
        });
        Ok(Self {
            shown: shown.collect(),
            held,
            ..Self::default()
        })
    }
}

impl Conversation {
    /// A file that is read may say a proposal's words, or turn out to be a site its message links.
    pub(crate) fn hold_files(&mut self, cx: &mut Context<Self>) {
        let files = (self.files.take()).unwrap_or_else(|| cx.new(|_| Files::default()));
        cx.subscribe(&files, |chat, _, _: &Landed, cx| {
            chat.settle_shown_links(cx);
            chat.settle_proposals(cx);
            if chat.settle_picture_up() {
                cx.notify();
            }
        })
        .detach();
        self.files = Some(files);
    }

    pub(crate) fn files_held(&self) -> &Entity<Files> {
        self.files.as_ref().expect("held since the view attached")
    }

    pub(crate) fn files(&self) -> Ref<'_, Files> {
        self.files_held().get()
    }

    /// What the host draws of the files `draft` carries. One that carries none reads none, so its
    /// composer is not drawn again as a message's picture lands.
    pub(crate) fn shows_of(&self, draft: &crate::composer::Draft) -> Shows {
        match draft.attachments.is_empty() {
            true => Shows::default(),
            false => self.files().shows.unwrap_or_default(),
        }
    }

    pub(crate) fn files_mut(&self) -> EntityMut<'_, Files> {
        self.files_held().as_mut()
    }
}

impl Files {
    pub(crate) fn shown(&self, file: &Attachment) -> Option<&Shown> {
        self.shown.get(&key_of(file))
    }

    /// What was read of `file`, once all of it was.
    pub(crate) fn whole(&self, file: &Attachment) -> Option<&Shown> {
        let is_read = self.unread(file).is_none();
        self.shown(file).filter(|_| is_read)
    }

    pub(crate) fn unread(&self, file: &Attachment) -> Option<Unread> {
        self.unread.get(&key_of(file)).map(|sought| sought.unread)
    }

    pub(crate) fn has_chunks(&self, file: &Attachment) -> bool {
        self.shown(file).is_some_and(|shown| shown.chunks.is_some())
    }

    pub(crate) fn chunks(&self, file: &Attachment) -> Option<Vec<[u8; 32]>> {
        self.shown(file)?.chunks.clone()
    }

    /// `file` to be attached again, once its chunks are known. One of a sealed folder is none: its
    /// chunks open by a key its own meta has, which a new file of them would not.
    pub(crate) fn kept(&self, file: &Attachment) -> Option<Kept> {
        let shown = self.shown(file)?;
        let sealed = match &shown.locked {
            Locked::No => None,
            Locked::ByItsMessage(sealed) => Some(sealed.clone()),
            Locked::ByItsFolder => return None,
        };
        Some(Kept {
            file: file.clone(),
            chunks: shown.chunks.clone()?,
            voice: shown.voice.clone(),
            sealed,
        })
    }

    /// A file this device put up is read by that: `shown` is all a read of it would find.
    pub(crate) fn put_here(&mut self, landed: FileKey, shown: Shown, cx: &mut Context<Self>) {
        self.shown.insert(landed, shown);
        cx.emit(Landed);
        cx.notify();
    }

    /// What was read of `again` stands for the file its bytes landed as, which reads the rest itself
    /// where that read has not ended.
    pub(crate) fn reads_as(&mut self, again: &FileKey, landed: Attachment, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.get(again).cloned() else {
            return;
        };
        self.shown.insert(key_of(&landed), shown);
        if self.unread.contains_key(again) {
            self.read(landed, None, cx);
        }
        cx.notify();
    }

    pub(crate) fn picture(&self, file: &Attachment) -> Option<Picture> {
        self.shown(file)?.picture.clone()
    }

    /// The blobs a picture's colours are read of, once its file is read; none of a file that holds
    /// no picture.
    pub(crate) fn picture_blobs(&self, file: &Attachment) -> Option<Option<Vec<[u8; 32]>>> {
        match (self.unread(file), self.shown(file)) {
            (Some(Unread::Reading), _) | (None, None) => None,
            (Some(Unread::Absent | Unread::Failed), _) => Some(None),
            (None, Some(shown)) => Some((shown.picture.as_ref()).and(shown.chunks.clone())),
        }
    }

    pub(crate) fn holds_a_site(&self, file: &Attachment) -> bool {
        self.shown(file).is_some_and(|shown| shown.site)
    }

    pub(crate) fn plays_video(&self, file: &Attachment) -> bool {
        super::plays_video(file, self.shows.unwrap_or_default(), self.host_plays_videos)
    }

    pub(crate) fn tile(&self, file: &Attachment) -> Tile {
        if let Some(poster) = self.poster(file) {
            return Tile::Video(poster);
        }
        match (self.unread(file), self.shown(file)) {
            (Some(Unread::Absent), _) => Tile::Missing,
            (Some(Unread::Failed), _) => Tile::Failed,
            (Some(Unread::Reading), _) => Tile::Opening,
            (None, None) if is_on_its_way(file) => Tile::NoPicture,
            (None, None) => {
                let is_read = self.shows.is_none();
                debug_assert!(is_read, "{} is drawn and nothing reads it", file.path);
                Tile::Opening
            }
            (None, Some(_)) => Tile::NoPicture,
        }
    }

    /// Holds the files `wanted` names, in its order: one no longer wanted ends its read, and one
    /// that is new begins its own, with what `opens` it where its message is sealed.
    pub(crate) fn hold(
        &mut self,
        wanted: &[&Attachment],
        opens: impl Fn(&Attachment) -> Option<SealedFile>,
        cx: &mut Context<Self>,
    ) {
        let mut held: BTreeSet<FileKey> = BTreeSet::new();
        let mut new: Vec<Attachment> = Vec::new();
        for file in wanted {
            let key = key_of(file);
            let known = self.shown.contains_key(&key) || self.unread.contains_key(&key);
            if held.insert(key) && !known {
                new.push((*file).clone());
            }
        }
        let gone: Vec<FileKey> = (self.unread.keys())
            .filter(|key| !held.contains(key))
            .cloned()
            .collect();
        if gone.is_empty() && new.is_empty() && held == self.held {
            return;
        }
        self.held = held;
        for key in gone {
            self.drop_read(&key);
        }
        for file in new {
            let sealed = opens(&file);
            self.read(file, sealed, cx);
        }
        cx.notify();
    }

    fn drop_read(&mut self, key: &FileKey) {
        self.follows.remove(key);
        self.reads.remove(key);
        self.unread.remove(key);
        self.shown.remove(key);
        self.moving.remove(key);
    }

    pub(crate) fn forget(&mut self) {
        self.follows.clear();
        self.reads.clear();
        self.unread.clear();
        self.shown.clear();
        self.moving.clear();
        self.photos_landed.clear();
    }

    pub(crate) fn retry(&mut self, cx: &mut Context<Self>) {
        let failed: Vec<Sought> = (self.unread)
            .extract_if(.., |_, sought| sought.unread == Unread::Failed)
            .map(|(_, sought)| sought)
            .collect();
        if failed.is_empty() {
            return;
        }
        for Sought { file, sealed, .. } in failed {
            self.drop_read(&key_of(&file));
            self.read(file, sealed, cx);
        }
        cx.notify();
    }

    fn read(&mut self, file: Attachment, sealed: Option<SealedFile>, cx: &mut Context<Self>) {
        let key = key_of(&file);
        let (once, sought) = (cx.host(), (file.clone(), sealed.clone()));
        let shows = self.shows.unwrap_or_default();
        let unread = Unread::Reading;
        self.unread.insert(
            key.clone(),
            Sought {
                file,
                sealed,
                unread,
            },
        );
        let at = key.clone();
        let follow = cx.keep(
            move |_, reading| {
                let (file, sealed) = sought.clone();
                super::locate(reading.host(), once.clone(), file, sealed, shows)
            },
            move |files, located, cx| files.located(at.clone(), located, cx),
        );
        self.follows.insert(key, follow);
    }

    fn located(
        &mut self,
        key: FileKey,
        located: Result<Option<Located>, Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(shows) = self.shows else {
            return;
        };
        let Some(Sought { file, unread, .. }) = self.unread.get_mut(&key) else {
            return;
        };
        let was = *unread;
        *unread = match &located {
            Ok(Some(_)) => Unread::Reading,
            Ok(None) => Unread::Absent,
            Err(_) => Unread::Failed,
        };
        if *unread != was {
            cx.notify();
        }
        let Ok(Some(located)) = located else {
            self.reads.remove(&key);
            return;
        };
        let is_a_picture = of_type(&file.content_type, &file.name, shows) == Preview::Picture;
        let read = super::read_attachment(cx.host(), file.clone(), located.clone(), shows);
        if is_a_picture {
            let shown = self.shown.entry(key.clone()).or_default();
            shown.chunks = Some(chunks(&located.blobs));
            shown.locked = located.locked.clone();
            cx.notify();
        }
        let at = key.clone();
        let read = cx.land(read, move |files, read, cx| {
            cx.notify();
            files.reads.remove(&at);
            match read {
                Ok(shown) => {
                    files.follows.remove(&at);
                    files.unread.remove(&at);
                    files.shown.insert(at, shown);
                    cx.emit(Landed);
                }
                Err(_) => {
                    if let Some(sought) = files.unread.get_mut(&at) {
                        sought.unread = Unread::Failed;
                    }
                }
            }
        });
        self.reads.insert(key, read);
    }

    pub(crate) fn silence(&mut self) {
        self.watching = None;
        self.listening = None;
    }

    pub(crate) fn stop_sound(&mut self, cx: &mut Context<Self>) {
        self.listening = None;
        cx.notify();
    }

    pub(crate) fn sound_refused(&self, file: &Attachment) -> Option<&str> {
        let (key, why) = self.sound_refused.as_ref()?;
        (*key == key_of(file)).then_some(why.as_str())
    }

    pub(crate) fn watching_at(&self, key: &FileKey, at: Place) -> Option<&Watching> {
        (self.watching.as_ref()).filter(|watching| watching.key == *key && watching.at == at)
    }

    pub(crate) fn started_here(&self, key: &FileKey, id: &str) -> Option<&Watching> {
        self.watching.as_ref().filter(|watching| {
            watching.key == *key
                && watching
                    .origin
                    .as_ref()
                    .is_some_and(|origin| origin.id == id)
        })
    }

    pub(crate) fn can_watch(&self, file: &Attachment) -> bool {
        self.plays_video(file) && !self.watch_refused.contains_key(&key_of(file))
    }

    pub(crate) fn poster(&self, file: &Attachment) -> Option<VideoFile> {
        self.can_watch(file).then(|| self.streamed(file)).flatten()
    }

    fn streamed(&self, file: &Attachment) -> Option<VideoFile> {
        let blobs = self.chunks(file)?;
        let lengths = match SealedFile::named_by(file) {
            Some(_) => (0..blobs.len() as u64)
                .map(|index| segments::length(file.size, index))
                .collect(),
            None => files_trait::blob_lengths(file.size).collect(),
        };
        Some(VideoFile {
            name: file.name.clone(),
            lengths,
            blobs,
        })
    }

    pub(crate) fn press_video(
        &mut self,
        file: &Attachment,
        origin: Option<(Pane, &str)>,
        cx: &mut Context<Self>,
    ) {
        self.press_video_in(std::slice::from_ref(file), 0, origin, cx);
    }

    pub(crate) fn press_video_in(
        &mut self,
        files: &[Attachment],
        selected: usize,
        origin: Option<(Pane, &str)>,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = files.get(selected) else {
            return;
        };
        let key = key_of(file);
        let here = match origin {
            Some((_, id)) => self
                .started_here(&key, id)
                .filter(|watching| watching.at == Place::Card),
            None => self.watching_at(&key, Place::Gallery),
        };
        if here.is_some() {
            return self.play_video(PlayAct::PlayOrPause, cx);
        }
        let Some(file) = self.streamed(file) else {
            return;
        };
        self.silence();
        self.watch_refused.remove(&key);
        let in_message = cx.touch() && origin.is_some();
        self.watching = Some(Watching {
            tap: in_message.then(|| VideoTap {
                files: files.to_vec(),
                selected,
            }),
            key,
            file,
            played: Played::asked_for(),
            at: if origin.is_some() {
                Place::Card
            } else {
                Place::Gallery
            },
            origin: origin.map(|(pane, id)| Origin {
                pane,
                id: id.to_owned(),
            }),
        });
        cx.notify();
    }

    pub(crate) fn play_video(&mut self, act: PlayAct, cx: &mut Context<Self>) {
        let Some(watching) = self.watching.as_mut() else {
            return;
        };
        if !matches!(act, PlayAct::Laid { .. }) {
            watching.tap = None;
        }
        if watching.played.does(act) {
            cx.notify();
        }
    }

    pub(crate) fn picture_played(&self, key: &FileKey) -> Played {
        self.moving.get(key).cloned().unwrap_or_default()
    }

    pub(crate) fn play_picture(&mut self, key: &FileKey, act: PlayAct, cx: &mut Context<Self>) {
        let played = self.moving.get_mut(key);
        if played.is_some_and(|played| played.does(act)) {
            cx.notify();
        }
    }

    pub(crate) fn picture_told(
        &mut self,
        key: &FileKey,
        state: &MediaState,
        cx: &mut Context<Self>,
    ) {
        let played = self.moving.entry(key.clone()).or_default();
        if played.told(state) == PlayTold::Look {
            cx.notify();
        }
    }

    pub(crate) fn stop_video(&mut self, cx: &mut Context<Self>) {
        self.watching = None;
        cx.notify();
    }

    pub(crate) fn watches_in_the_gallery(&self) -> bool {
        (self.watching.as_ref()).is_some_and(|watching| watching.at == Place::Gallery)
    }

    pub(crate) fn awaits_video(&self) -> bool {
        self.watching
            .as_ref()
            .is_some_and(|film| film.tap.is_some())
    }

    pub(crate) fn leave_video_tap(&mut self, cx: &mut Context<Self>) {
        if let Some(film) = &mut self.watching {
            film.tap = None;
            cx.notify();
        }
    }

    pub(crate) fn video_state(
        &mut self,
        key: &FileKey,
        piece: Option<&str>,
        state: &MediaState,
        cx: &mut Context<Self>,
    ) -> Option<VideoTap> {
        let watching = self
            .watching
            .as_mut()
            .filter(|watching| watching.key == *key);
        let mut here = match (piece, watching) {
            (Some(id), Some(watching)) if id == watching.piece() => Some(watching),
            (None, None) if !self.watch_refused.contains_key(key) => None,
            _ => return None,
        };
        let in_gallery = here
            .as_ref()
            .is_some_and(|watching| watching.at == Place::Gallery);
        let told = (here.as_mut()).map(|watching| watching.played.told(state));
        let goes_on = here
            .as_ref()
            .is_some_and(|watching| watching.played.moves());
        let watched_here = here.is_some();
        let is_drawn = match told {
            Some(PlayTold::Look) => true,
            Some(PlayTold::Second) => in_gallery,
            Some(PlayTold::Nothing) | None => false,
        };
        let tap = match state.status {
            MediaStatus::Starting => None,
            _ => here.and_then(|watching| watching.tap.take()),
        };
        let redraw = is_drawn || tap.is_some();
        let cannot_open = matches!(state.status, MediaStatus::Unsupported | MediaStatus::Failed);
        if let Some(tap) = tap.filter(|_| cannot_open) {
            self.watch_refused.insert(key.clone(), VideoRefusal::Viewer);
            self.watching = None;
            cx.notify();
            return Some(tap);
        }
        let refused = match &state.status {
            MediaStatus::Gone if goes_on => {
                self.watch_refused.remove(key);
                cx.notify();
                return None;
            }
            MediaStatus::Starting | MediaStatus::Live => {
                if redraw {
                    cx.notify();
                }
                return None;
            }
            MediaStatus::Gone => None,
            MediaStatus::Unsupported => Some(words::VIDEO_UNSUPPORTED.to_owned()),
            MediaStatus::Failed
            | MediaStatus::Denied
            | MediaStatus::Busy
            | MediaStatus::NoDevice => Some(match state.detail.is_empty() {
                true => words::VIDEO_FAILED.to_owned(),
                false => state.detail.clone(),
            }),
        };
        match refused {
            Some(sentence) => {
                if watched_here {
                    self.unplayed = Some(self.next_unplayed(&sentence));
                }
                self.watch_refused
                    .insert(key.clone(), VideoRefusal::Stopped(sentence));
            }
            None if watched_here => {
                self.watch_refused.remove(key);
            }
            None => return None,
        }
        if watched_here {
            self.watching = None;
        }
        cx.notify();
        None
    }

    pub(crate) fn listened(&self, file: &Attachment) -> Option<(bool, Heard)> {
        let key = key_of(file);
        (self.listening.as_ref())
            .filter(|listening| listening.key == key)
            .map(|listening| (listening.paused, listening.heard))
    }

    pub(crate) fn listen(&mut self, file: &Attachment, cx: &mut Context<Self>) {
        let key = key_of(file);
        let listening = self.listening.as_mut();
        if let Some(listening) = listening.filter(|listening| listening.key == key) {
            listening.paused = !listening.paused;
            if let (false, Heard::Held(at)) = (listening.paused, listening.heard) {
                listening.heard = Heard::Going(at);
            }
            return cx.notify();
        }
        let Some(file) = self.streamed(file) else {
            return;
        };
        self.silence();
        self.sound_refused = None;
        self.listening = Some(Listening {
            key,
            file,
            paused: false,
            heard: Heard::Waiting,
        });
        cx.notify();
    }

    pub(crate) fn voice_told(&mut self, key: &FileKey, state: &MediaState, cx: &mut Context<Self>) {
        let listening = self.listening.as_mut();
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
        self.listening = None;
        if let Some(why) = &refused {
            self.unplayed = Some(self.next_unplayed(why));
        }
        self.sound_refused = refused.map(|why| (key.clone(), why));
        cx.notify();
    }

    fn next_unplayed(&self, why: &str) -> (u64, String) {
        let before = self.unplayed.as_ref().map_or(0, |(number, _)| *number);
        (before + 1, why.to_owned())
    }
}
