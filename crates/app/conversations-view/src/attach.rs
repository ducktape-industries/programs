//! A draft's files as they go up (picked, pasted or dropped; put, then committed to files under the
//! draft's message, landed once a block holds them), and the files messages carry, read by the file
//! object chat holds for each, else by its path and snapshot: each one's chunks to save, its picture.
pub(crate) mod gallery;

use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) use view::pictures::Picture;

use conversations_contract::Block;
use conversations_contract::message::Attachment;
use files_contract::{BlobId, Change, Content};
use futures::StreamExt;
use view::file_preview::{Preview, Shows, of_type};
use view::prelude::*;

use crate::composer::{Attaching, Target, Upload, attachments, editor_id};
use crate::seals::Seal;
use crate::voice::Voice;
use crate::{Conversation, Pane, words};

#[derive(Clone, Default)]
pub(crate) struct Shown {
    pub(crate) chunks: Option<Vec<[u8; 32]>>,
    pub(crate) picture: Option<Picture>,
    pub(crate) site: bool,
    pub(crate) text: Option<String>,
    pub(crate) voice: Option<Voice>,
}

pub(crate) type Incoming = (Picked, Option<Voice>);

const END_RECORD: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const DIRECTORY_ENTRY: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
const END_RECORD_BYTES: u64 = 22;
const COMMENT_MOST: u64 = u16::MAX as u64;

pub(crate) type FileKey = (String, [u8; 32]);

type Filing = (u64, String, String, Selected);

/// What a commit puts at an attachment's path.
#[derive(Clone, Debug)]
struct Selected {
    size: u64,
    chunks: Vec<BlobId>,
    meta: BTreeMap<String, String>,
}

fn held(
    channel: &str,
    message: &str,
    uploader: Option<u64>,
    files: &mut [Attaching],
) -> Vec<Filing> {
    files
        .iter_mut()
        .filter_map(|file| {
            let Upload::Held(chunks) = &file.upload else {
                return None;
            };
            let chunks = chunks.iter().copied().map(BlobId::Sha256).collect();
            let path = attachments::path(channel, message, &file.name);
            let change = Selected {
                meta: attachments::meta(channel, message, uploader, file),
                size: file.size,
                chunks,
            };
            file.upload = Upload::Committing;
            Some((file.id, file.name.clone(), path, change))
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unread {
    Absent,
    Failed,
    Reading,
}

// What a tile of a message's gallery shows.
#[derive(Debug, PartialEq)]
pub(crate) enum Tile<'a> {
    Picture(&'a Picture),
    Video(VideoFile),
    Opening,
    Missing,
    Failed,
    NoPicture,
}

/// The object an attachment is kept as, and the blobs its bytes are in.
#[derive(Clone, Debug, PartialEq)]
struct Located {
    file: BlobId,
    size: u64,
    blobs: Vec<BlobId>,
    voice: Option<Voice>,
}

pub(crate) struct Opening {
    pub(crate) key: FileKey,
    at: Spot,
    _asked: view::Task<()>,
}

type Spot = Option<String>;

pub(crate) struct Playing {
    pub(crate) key: FileKey,
    _asked: view::Task<()>,
}

pub(crate) struct Watching {
    pub(crate) key: FileKey,
    pub(crate) file: VideoFile,
    pub(crate) paused: bool,
    pub(crate) at: Place,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Card,
    Gallery,
}

pub(crate) fn plays_video(file: &Attachment, shows: Shows, host_plays_videos: bool) -> bool {
    host_plays_videos && of_type(&file.content_type, &file.name, shows) == Preview::Video
}

pub(crate) enum Enlarged {
    Gallery(gallery::Gallery),
    Face { account: u64, name: String },
}

pub(crate) fn release(file: Option<u64>, cx: &mut Context<Conversation>) {
    if let Some(file) = file {
        cx.host().notify::<FileRelease>(vec![file]);
    }
}

pub(crate) fn stop<'a>(
    files: impl Iterator<Item = &'a mut Attaching>,
    draft: &str,
    why: &str,
    lets_go: impl Fn(&mut Attaching) -> Option<u64>,
    uploads: &mut BTreeMap<(String, u64), view::Task<()>>,
    cx: &mut Context<Conversation>,
) {
    for file in files.filter(|file| file.is_unfinished()) {
        file.fail(why.to_owned());
        release(lets_go(file), cx);
        uploads.remove(&(draft.to_owned(), file.id));
    }
}

fn release_all(files: &[Picked], cx: &mut Context<Conversation>) {
    if !files.is_empty() {
        cx.host()
            .notify::<FileRelease>(files.iter().map(|file| file.file).collect());
    }
}

fn release_incoming(files: &[Incoming], cx: &mut Context<Conversation>) {
    let files: Vec<Picked> = files.iter().map(|(file, _)| file.clone()).collect();
    release_all(&files, cx);
}

impl Conversation {
    pub(crate) fn replace_file(
        &mut self,
        attempt: crate::delivery::Attempt,
        id: u64,
        cx: &mut Context<Self>,
    ) {
        let ask = cx.host().ask::<FilePick>(Pick { multiple: false });
        cx.land(ask, move |chat, answer, cx| {
            let Ok(mut files) = answer else {
                return;
            };
            let Some(picked) = files.pop() else {
                return;
            };
            release_all(&files, cx);
            let selected = chat.drafts.get_mut(&attempt.key).and_then(|draft| {
                let fresh = draft.attached + 1;
                let post = draft.delivery(&attempt)?;
                let eligible = post.here && matches!(post.stage, crate::delivery::Stage::Failed(_));
                if !eligible {
                    return None;
                }
                let file = post
                    .files
                    .iter_mut()
                    .find(|file| file.id == id && file.failed().is_some())?;
                if file.original != picked.name {
                    post.stage =
                        crate::delivery::Stage::Failed(crate::words::pick_file(&file.original));
                    return None;
                }
                file.id = fresh;
                file.size = picked.size;
                file.upload = Upload::Putting { sent: 0 };
                file.file = Some(picked.file);
                post.stage = crate::delivery::Stage::Replacing;
                post.number += 1;
                let target = post.target.clone();
                draft.attached = fresh;
                Some((target, fresh))
            });
            if let Some((target, id)) = selected {
                chat.put(&target, id, picked.file, picked.size, cx);
                chat.advance(&target, cx);
            } else {
                release(Some(picked.file), cx);
                cx.notify();
            }
        })
        .detach();
    }

    pub(crate) fn pick_files(&mut self, target: Target, cx: &mut Context<Self>) {
        let ask = cx.host().ask::<FilePick>(Pick { multiple: true });
        cx.spawn(async move |this, cx| {
            let picked = ask.await;
            let _ = this.update(cx, |chat, cx| match picked {
                Ok(files) => chat.attach(&target, files, cx),
                Err(refusal) => chat.say(&target, design::sentence(&refusal), cx),
            });
        })
        .detach();
    }

    pub(crate) fn paste(&mut self, target: Target, cx: &mut Context<Self>) {
        let ask = cx.host().ask::<ClipboardFiles>(());
        cx.spawn(async move |this, cx| {
            let pasted = ask.await;
            let _ = this.update_in(cx, |chat, window, cx| match pasted {
                Ok(pasted) => chat.pasted(&target, pasted, window, cx),
                Err(refusal) => chat.say(&target, design::sentence(&refusal), cx),
            });
        })
        .detach();
    }

    fn pasted(
        &mut self,
        target: &Target,
        pasted: Pasted,
        window: &mut view::Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(target, Target::Post { .. }) && !pasted.files.is_empty() {
            return self.attach(target, pasted.files, cx);
        }
        release_all(&pasted.files, cx);
        let key = target.key();
        let blocks = conversations_contract::parse_message(pasted.text.trim());
        let pasted_quote = matches!(target, Target::Post { .. }) && blocks.len() == 1;
        let quoted = pasted_quote
            .then(|| {
                let chain = &self.session.chain_id;
                crate::links::quoted_reference(chain, &self.stored, &blocks[0])
            })
            .flatten();
        if let Some((link, _)) = quoted {
            let draft = self.drafts.entry(key.clone()).or_default();
            draft.quote = Some(link);
            draft.quote_preview = None;
            cx.notify();
            return;
        }
        let edit = self
            .drafts
            .get(&key)
            .and_then(|draft| draft.paste(&editor_id(&key), &pasted.text));
        if let Some(edit) = edit {
            window.dispatch(edit);
        }
        cx.notify();
    }

    fn say(&mut self, target: &Target, said: String, cx: &mut Context<Self>) {
        if let Some(draft) = self.drafts.get_mut(&target.key()) {
            draft.note = said;
        }
        cx.notify();
    }

    pub(crate) fn attach(&mut self, target: &Target, files: Vec<Picked>, cx: &mut Context<Self>) {
        let files = files.into_iter().map(|file| (file, None)).collect();
        self.take_in(target, files, cx);
    }

    pub(crate) fn take_in(
        &mut self,
        target: &Target,
        files: Vec<Incoming>,
        cx: &mut Context<Self>,
    ) {
        let posts = matches!(target, Target::Post { .. });
        let was_said = files.iter().any(|(_, voice)| voice.is_some());
        if !posts {
            return release_incoming(&files, cx);
        }
        if was_said {
            self.drafts.entry(target.key()).or_default();
        }
        if !self.drafts.contains_key(&target.key()) {
            return release_incoming(&files, cx);
        }
        match self.seal_wanted(target.channel(), cx) {
            Seal::Unknown => return self.picked_before_the_seal(target, files),
            Seal::Sealed => {
                return self.refuse_files(target, &files, words::SEALED_NO_FILES, cx);
            }
            Seal::Open => {}
        }
        let Some(draft) = self.drafts.get_mut(&target.key()) else {
            return release_incoming(&files, cx);
        };
        let attached: Vec<_> = (files.into_iter())
            .map(|(file, voice)| draft.attach(file, voice))
            .collect();
        for (id, file, size) in attached {
            self.read_photo(target, id, file, size, cx);
            self.put(target, id, file, size, cx);
        }
        self.post_what_waited(&target.key(), cx);
        self.advance(target, cx);
        cx.notify();
    }

    pub(crate) fn refuse_files(
        &mut self,
        target: &Target,
        files: &[Incoming],
        why: &str,
        cx: &mut Context<Self>,
    ) {
        release_incoming(files, cx);
        if let Some(draft) = self.drafts.get_mut(&target.key()) {
            draft.give_back_what_waits();
        }
        self.say(target, why.to_owned(), cx);
    }

    fn read_photo(
        &mut self,
        target: &Target,
        id: u64,
        file: u64,
        size: u64,
        cx: &mut Context<Self>,
    ) {
        let shows = self.shows.unwrap_or_default();
        let key = target.key();
        let draft = self.drafts.get_mut(&key);
        let file_of_it = draft.and_then(|draft| draft.file_mut(id));
        if !file_of_it.is_some_and(|attached| attached.is_picture(shows)) {
            return;
        }
        let read = cx.host().ask::<FileRead>(ReadFile {
            file,
            offset: 0,
            len: size,
        });
        cx.land(read, move |chat, read, cx| {
            let bytes = read.unwrap_or_default();
            let draft = chat.drafts.get_mut(&key);
            let Some(attached) = draft.and_then(|draft| draft.file_mut(id)) else {
                return;
            };
            attached.photo = view::picture::format_of(&bytes)
                .map(|format| Arc::new(Image::from_bytes(format, bytes)));
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn put(
        &mut self,
        target: &Target,
        id: u64,
        file: u64,
        size: u64,
        cx: &mut Context<Self>,
    ) {
        if size == 0 {
            return self.putting(target, id, Ok(Putting::Held(Vec::new())), cx);
        }
        let blobs = attachments::blobs(file, size);
        let mut putting = cx.host().subscribe::<OpPut>(PutBlobs { blobs });
        let on = target.clone();
        let task = cx.spawn(async move |this, cx| {
            while let Some(item) = putting.next().await {
                let last = !matches!(item, Ok(Putting::Sent(_)));
                let told = this.update(cx, |chat, cx| chat.putting(&on, id, item, cx));
                if last || told.is_err() {
                    return;
                }
            }
            let closed = Error::new(view::methods::refusal::REQUEST_CLOSED, words::PUT_CLOSED);
            let _ = this.update(cx, |chat, cx| chat.putting(&on, id, Err(closed), cx));
        });
        self.uploads.insert((target.key(), id), task);
    }

    fn putting(
        &mut self,
        target: &Target,
        id: u64,
        item: Result<Putting, Error>,
        cx: &mut Context<Self>,
    ) {
        let file = self
            .drafts
            .get_mut(&target.key())
            .and_then(|draft| draft.file_mut(id));
        let Some(file) = file.filter(|file| matches!(file.upload, Upload::Putting { .. })) else {
            return;
        };
        match item {
            Ok(Putting::Sent(sent)) => file.upload = Upload::Putting { sent },
            Ok(Putting::Held(chunks)) => {
                file.upload = Upload::Held(chunks);
                release(file.given_back(), cx);
            }
            Err(refusal) => {
                file.fail(design::sentence(&refusal));
                release(file.given_back(), cx);
            }
        }
        self.advance(target, cx);
        cx.notify();
    }

    pub(crate) fn advance(&mut self, target: &Target, cx: &mut Context<Self>) {
        self.name_posts(target, cx);
        let uploader = self.my_account();
        let key = target.key();
        let files_leave = (self.drafts.get(&key)).is_some_and(crate::composer::Draft::files_leave);
        if files_leave {
            match self.seal_wanted(target.channel(), cx) {
                Seal::Unknown => return self.project(cx),
                Seal::Sealed => self.drop_files_of_a_sealed_place(target, cx),
                Seal::Open => {}
            }
        }
        let Some(draft) = self.drafts.get_mut(&key) else {
            return;
        };
        let is_unnamed = draft.message_id.is_none() && !draft.minting;
        let mut files = draft.attachments.iter().filter(|_| is_unnamed);
        let next = files.find(|file| file.is_unfinished()).map(|file| file.id);
        if let Some(request) = next {
            draft.minting = true;
            let ask = cx.host().ask::<HostId>("message".into());
            let on = target.clone();
            cx.spawn(async move |this, cx| {
                let minted = ask.await;
                let _ = this.update(cx, |chat, cx| chat.minted(&on, request, minted, cx));
            })
            .detach();
        }
        let channel = target.channel();
        let mut commits = Vec::new();
        for waiting in draft.waiting.iter_mut().filter(|post| post.here) {
            if let Some(message) = &waiting.message_id {
                commits.extend(held(channel, message, uploader, &mut waiting.files));
            }
        }
        if let Some(message) = &draft.message_id {
            let filed = held(channel, message, uploader, &mut draft.attachments);
            draft
                .filed
                .extend(filed.iter().map(|(_, name, ..)| name.clone()));
            commits.extend(filed);
        }
        let posts: Vec<_> = draft
            .waiting
            .iter_mut()
            .filter_map(crate::composer::Waiting::advance)
            .collect();
        for (id, name, path, change) in commits {
            self.commit(target, id, path, change, words::attached(&name), cx);
        }
        self.project(cx);
        for attempt in posts {
            self.post_minted(attempt, cx);
        }
    }

    fn minted(
        &mut self,
        target: &Target,
        request: u64,
        minted: Result<String, Error>,
        cx: &mut Context<Self>,
    ) {
        let key = target.key();
        let Some(draft) = self.drafts.get_mut(&key) else {
            return;
        };
        draft.minting = false;
        let is_still_here = draft.attachments.iter().any(|file| file.id == request);
        if is_still_here {
            draft.filed.clear();
        }
        if is_still_here && draft.message_id.is_none() {
            match minted {
                Ok(id) => draft.message_id = Some(id),
                Err(refusal) => {
                    let why = design::sentence(&refusal);
                    let files = draft.attachments.iter_mut();
                    stop(
                        files,
                        &key,
                        &why,
                        Attaching::given_back,
                        &mut self.uploads,
                        cx,
                    );
                }
            }
        }
        self.advance(target, cx);
        cx.notify();
    }

    fn commit(
        &mut self,
        target: &Target,
        id: u64,
        path: String,
        selected: Selected,
        said: String,
        cx: &mut Context<Self>,
    ) {
        let op = files_contract::Op::Commit {
            base: None,
            message: said,
            changes: vec![Change::Put {
                path: path.clone(),
                exec: false,
                meta: selected.meta.clone(),
                content: Content::Chunks {
                    size: selected.size,
                    chunks: selected.chunks.clone(),
                },
            }],
        };
        let ask = cx.host().ask::<Submit<files_contract::Contract>>(op);
        let on = target.clone();
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let mut moved = host.subscribe::<Changes<files_contract::Contract>>(());
            let landed = async {
                let answer = ask.await;
                let until = match &answer {
                    Ok(
                        view::methods::Submitted::Applied { until, .. }
                        | view::methods::Submitted::InDoubt { until, .. },
                    ) => *until,
                    _ => {
                        let why = design::failure(&answer).unwrap_or_default();
                        return Err(words::not_up_because(&why, &path));
                    }
                };
                let mut past = false;
                loop {
                    if let Some(snapshot) = held_at(&host, &path, &selected).await? {
                        return Ok(snapshot);
                    }
                    if past {
                        return Err(words::NOT_LANDED.to_owned());
                    }
                    past = match moved.next().await {
                        Some(Ok(change)) => change.is_some_and(|change| change.height > until),
                        Some(Err(refusal)) => return Err(design::sentence(&refusal)),
                        None => true,
                    };
                }
            }
            .await;
            let _ = this.update(cx, |chat, cx| {
                if let (Ok(snapshot), Some(voice)) = (&landed, Voice::in_meta(&selected.meta)) {
                    let shown = Shown {
                        chunks: Some(chunks(&selected.chunks)),
                        voice: Some(voice),
                        ..Shown::default()
                    };
                    chat.shown_files.insert((path.clone(), *snapshot), shown);
                }
                chat.committed(&on, id, path, landed, cx);
            });
        })
        .detach();
    }

    fn committed(
        &mut self,
        target: &Target,
        id: u64,
        path: String,
        landed: Result<[u8; 32], String>,
        cx: &mut Context<Self>,
    ) {
        let file = self
            .drafts
            .get_mut(&target.key())
            .and_then(|draft| draft.file_mut(id));
        let left: Option<(String, [u8; 32])> = match file {
            Some(file) if !matches!(file.upload, Upload::Committing) => return,
            Some(file) => {
                file.upload = match landed {
                    Ok(snapshot) => {
                        release(file.file.take(), cx);
                        Upload::Landed(Attachment {
                            path,
                            snapshot,
                            name: file.name.clone(),
                            size: file.size,
                            content_type: file.content_type.clone(),
                        })
                    }
                    Err(why) => Upload::Failed(why),
                };
                let seen = self.enlarged.as_mut();
                if let (Some(landed), Some(Enlarged::Gallery(gallery))) = (file.landed(), seen) {
                    let staged = attachments::on_its_way(&target.key(), file);
                    gallery.landed(&staged, landed);
                }
                None
            }
            None => landed.ok().map(|snapshot| (path, snapshot)),
        };
        if let Some(filed) = left {
            self.remove_filed(vec![filed], cx);
        }
        self.advance(target, cx);
        cx.notify();
    }

    pub(crate) fn remove_filed(&mut self, filed: Vec<(String, [u8; 32])>, cx: &mut Context<Self>) {
        for (path, snapshot) in filed {
            let name = path.rsplit('/').next().unwrap_or_default().to_owned();
            let op = files_contract::Op::Commit {
                base: Some(BlobId::Sha256(snapshot)),
                message: words::unattached(&name),
                changes: vec![Change::Remove { path }],
            };
            let ask = cx.host().ask::<Submit<files_contract::Contract>>(op);
            cx.spawn(async move |this, cx| {
                let answer = ask.await;
                if let Some(said) = design::failure(&answer) {
                    let _ = this.update(cx, |chat, cx| {
                        chat.notice = said;
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }

    pub(crate) fn remove_file(&mut self, target: &Target, id: u64, cx: &mut Context<Self>) {
        let key = target.key();
        let Some(draft) = self.drafts.get_mut(&key) else {
            return;
        };
        let Some(at) = draft
            .attachments
            .iter()
            .position(|file| file.id == id && !file.sent)
        else {
            return;
        };
        let mut gone = draft.attachments.remove(at);
        self.uploads.remove(&(key, id));
        release(gone.file.take(), cx);
        if let Upload::Landed(file) = gone.upload {
            if self.listened(&file).is_some() {
                self.silence();
            }
            self.remove_filed(vec![(file.path, file.snapshot)], cx);
        }
        self.advance(target, cx);
        cx.notify();
    }

    pub(crate) fn kept_files(&self, pane: Pane, seq: u64) -> Vec<Attachment> {
        let messages = self.messages(pane);
        let Some(message) = messages.iter().find(|message| message.seq == seq) else {
            return Vec::new();
        };
        conversations_contract::every_block(&message.blocks)
            .filter_map(|block| match block {
                Block::Attachment(file) => Some(file.clone()),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn message_id_at(&self, pane: Pane, seq: u64) -> Option<String> {
        let messages = self.messages(pane);
        let message = messages.iter().find(|message| message.seq == seq)?;
        Some(message.id.clone())
    }

    pub(crate) fn settle_files(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else {
            self.drop_unread_files(|_| false);
            return;
        };
        let Some(shows) = self.shows else {
            return;
        };
        let posted = room
            .held_rows()
            .filter(|row| !row.deleted)
            .flat_map(|row| conversations_contract::every_block(&row.blocks))
            .filter_map(|block| match block {
                Block::Attachment(file) => Some(file),
                _ => None,
            })
            .filter(|file| !attachments::is_on_its_way(file));
        let drafted = self
            .drafts
            .values()
            .flat_map(|draft| draft.attachments.iter())
            .filter(|file| file.is_picture(shows) || file.voice.is_some())
            .filter_map(Attaching::landed);
        let mut unread: Vec<Attachment> = Vec::new();
        let mut held: std::collections::BTreeSet<FileKey> = std::collections::BTreeSet::new();
        for file in posted.chain(drafted) {
            let key = (file.path.clone(), file.snapshot);
            let known = self.shown_files.contains_key(&key) || self.unread_files.contains_key(&key);
            let wanted = held.insert(key) && !known;
            if wanted {
                unread.push(file.clone());
            }
        }
        self.drop_unread_files(|key| held.contains(key));
        for file in unread {
            self.read_file(file, cx);
        }
        let unread = &self.unread_files;
        self.file_follows.retain(|key, _| unread.contains_key(key));
    }

    pub(crate) fn shown_picture(&self, file: &Attachment) -> Option<Picture> {
        let key = (file.path.clone(), file.snapshot);
        self.shown_files.get(&key)?.picture.clone()
    }

    pub(crate) fn tile(&self, file: &Attachment) -> Tile<'_> {
        let key = (file.path.clone(), file.snapshot);
        let shown = self.shown_files.get(&key);
        if let Some(picture) = shown.and_then(|shown| shown.picture.as_ref()) {
            return Tile::Picture(picture);
        }
        let poster = (self.plays_video(file) && !self.watch_refused.contains_key(&key))
            .then(|| self.unwatched(file, Place::Card))
            .flatten();
        if let Some(poster) = poster {
            return Tile::Video(poster.file);
        }
        let unread = self.unread_files.get(&key).map(|(_, unread)| *unread);
        match (unread, shown) {
            (Some(Unread::Absent), _) => Tile::Missing,
            (Some(Unread::Failed), _) => Tile::Failed,
            (Some(Unread::Reading), _) => Tile::Opening,
            (None, None) => Tile::Opening,
            (None, Some(_)) => Tile::NoPicture,
        }
    }

    pub(crate) fn forget_files(&mut self) {
        self.file_follows.clear();
        self.file_reads.clear();
        self.unread_files.clear();
        self.shown_files.clear();
    }

    pub(crate) fn retry_files(&mut self) {
        let failed: Vec<FileKey> = (self.unread_files.iter())
            .filter(|(_, (_, unread))| *unread == Unread::Failed)
            .map(|(key, _)| key.clone())
            .collect();
        self.drop_unread_files(|key| !failed.contains(key));
    }

    fn drop_unread_files(&mut self, keep: impl Fn(&FileKey) -> bool) {
        let dropped: Vec<FileKey> = (self.unread_files.keys())
            .filter(|key| !keep(key))
            .cloned()
            .collect();
        for key in dropped {
            self.file_follows.remove(&key);
            self.file_reads.remove(&key);
            self.unread_files.remove(&key);
            self.shown_files.remove(&key);
        }
    }

    fn read_file(&mut self, file: Attachment, cx: &mut Context<Self>) {
        let key = (file.path.clone(), file.snapshot);
        let (once, sought) = (cx.host(), file.clone());
        self.unread_files
            .insert(key.clone(), (file, Unread::Reading));
        let at = key.clone();
        let follow = cx.keep(
            move |_, reading| locate(reading.host(), once.clone(), sought.clone()),
            move |chat, located, cx| chat.file_located(at.clone(), located, cx),
        );
        self.file_follows.insert(key, follow);
    }

    fn file_located(
        &mut self,
        key: FileKey,
        located: Result<Option<Located>, Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(shows) = self.shows else {
            return;
        };
        let Some((file, unread)) = self.unread_files.get_mut(&key) else {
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
            self.file_reads.remove(&key);
            return;
        };
        let is_a_picture = of_type(&file.content_type, &file.name, shows) == Preview::Picture;
        let read = read_attachment(cx.host(), file.clone(), located.clone(), shows);
        if is_a_picture {
            let shown = self.shown_files.entry(key.clone()).or_default();
            shown.chunks = Some(chunks(&located.blobs));
            cx.notify();
        }
        let at = key.clone();
        let read = cx.land(read, move |chat, read, cx| {
            cx.notify();
            chat.file_reads.remove(&at);
            match read {
                Ok(shown) => {
                    chat.unread_files.remove(&at);
                    chat.shown_files.insert(at, shown);
                    chat.read_grounds(cx);
                }
                Err(_) => {
                    if let Some((_, unread)) = chat.unread_files.get_mut(&at) {
                        *unread = Unread::Failed;
                    }
                }
            }
        });
        self.file_reads.insert(key, read);
    }

    pub(crate) fn save_file(&mut self, file: &Attachment, cx: &mut Context<Self>) {
        if let Some(saving) = self.saving(file, cx) {
            saving.detach();
        }
    }

    pub(crate) fn play_sound(&mut self, file: &Attachment, cx: &mut Context<Self>) {
        let key = (file.path.clone(), file.snapshot);
        let shown = self.shown_files.get(&key);
        let Some(blobs) = shown.and_then(|shown| shown.chunks.clone()) else {
            return;
        };
        let sound = SaveFile {
            name: file.name.clone(),
            blobs,
        };
        let ask = cx.host().ask::<SoundPlay>(sound);
        let played = key.clone();
        let asked = cx.spawn(async move |this, cx| {
            let answer = ask.await;
            let _ = this.update(cx, |chat, cx| {
                chat.playing = None;
                if let Err(refusal) = answer {
                    chat.sound_refused = Some((played, design::sentence(&refusal)));
                }
                cx.notify();
            });
        });
        self.silence();
        self.sound_refused = None;
        self.playing = Some(Playing { key, _asked: asked });
        cx.notify();
    }

    pub(crate) fn plays_video(&self, file: &Attachment) -> bool {
        plays_video(file, self.shows.unwrap_or_default(), self.host_plays_videos)
    }

    pub(crate) fn watching_at(&self, key: &FileKey, at: Place) -> Option<&Watching> {
        (self.watching.as_ref()).filter(|watching| watching.key == *key && watching.at == at)
    }

    pub(crate) fn unwatched(&self, file: &Attachment, at: Place) -> Option<Watching> {
        let key = (file.path.clone(), file.snapshot);
        let blobs = self.shown_files.get(&key)?.chunks.clone()?;
        let file = VideoFile {
            name: file.name.clone(),
            lengths: files_contract::chunk_lengths(file.size, blobs.len()),
            blobs,
        };
        Some(Watching {
            key,
            file,
            paused: true,
            at,
        })
    }

    pub(crate) fn watch_video(&mut self, file: &Attachment, at: Place, cx: &mut Context<Self>) {
        let Some(unwatched) = self.unwatched(file, at) else {
            return;
        };
        self.silence();
        self.watch_refused.remove(&unwatched.key);
        self.watching = Some(Watching {
            paused: false,
            ..unwatched
        });
        cx.notify();
    }

    pub(crate) fn pause_or_resume_video(&mut self, cx: &mut Context<Self>) {
        if let Some(watching) = self.watching.as_mut() {
            watching.paused = !watching.paused;
            cx.notify();
        }
    }

    pub(crate) fn stop_video(&mut self, cx: &mut Context<Self>) {
        self.watching = None;
        cx.notify();
    }

    pub(crate) fn leave_gallery_video(&mut self) {
        if (self.watching.as_ref()).is_some_and(|watching| watching.at == Place::Gallery) {
            self.watching = None;
        }
    }

    pub(crate) fn enlarge(&mut self, enlarged: Option<Enlarged>) {
        self.leave_gallery_video();
        self.enlarged = enlarged;
    }

    pub(crate) fn video_state(
        &mut self,
        key: &FileKey,
        at: Place,
        state: &MediaState,
        cx: &mut Context<Self>,
    ) {
        let watched_here = self.watching_at(key, at).is_some();
        let refused = match &state.status {
            MediaStatus::Starting | MediaStatus::Live => return,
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
                self.watch_refused.insert(key.clone(), sentence);
            }
            None if watched_here => {
                self.watch_refused.remove(key);
            }
            None => return,
        }
        if watched_here {
            self.watching = None;
        }
        cx.notify();
    }

    pub(crate) fn stop_sound(&mut self, cx: &mut Context<Self>) {
        self.playing = None;
        cx.notify();
    }

    pub(crate) fn settle_opening(&mut self) {
        let here = self.spot();
        let left = self
            .opening
            .as_ref()
            .is_some_and(|opening| opening.at != here);
        if left {
            self.opening = None;
        }
    }

    fn spot(&self) -> Spot {
        self.room.as_ref().map(|room| room.id.clone())
    }

    fn saving(&mut self, file: &Attachment, cx: &mut Context<Self>) -> Option<view::Task<()>> {
        let key = (file.path.clone(), file.snapshot);
        let shown = self.shown_files.get(&key);
        let blobs = shown.and_then(|shown| shown.chunks.clone())?;
        let save = SaveFile {
            name: file.name.clone(),
            blobs,
        };
        let ask = cx.host().ask::<FileSave>(save);
        let saving = cx.spawn(async move |this, cx| {
            let answer = ask.await;
            let _ = this.update(cx, |chat, cx| {
                let opened = chat
                    .opening
                    .as_ref()
                    .is_some_and(|opening| opening.key == key);
                if opened {
                    chat.opening = None;
                }
                if let Err(refusal) = answer {
                    chat.notice = design::sentence(&refusal);
                }
                cx.notify();
            });
        });
        Some(saving)
    }

    pub(crate) fn holds_a_site(&self, file: &Attachment) -> bool {
        self.shown_files
            .get(&(file.path.clone(), file.snapshot))
            .is_some_and(|shown| shown.site)
    }

    pub(crate) fn enlarge_face(&mut self, account: u64, name: String, cx: &mut Context<Self>) {
        self.close_menu();
        self.enlarge(Some(Enlarged::Face { account, name }));
        cx.notify();
    }

    pub(crate) fn open_in_files(&mut self, path: &str, cx: &mut Context<Self>) {
        self.enlarge(None);
        match crate::links::file_link(&self.session.chain_id, path) {
            Some(url) => cx.host().open_link(&url),
            None => cx.host().log("no link to open: the session names no chain"),
        }
        cx.notify();
    }
}

async fn held_at(host: &Host, path: &str, selected: &Selected) -> Result<Option<[u8; 32]>, String> {
    let stat = files_contract::ask::Stat {
        path: path.to_owned(),
        at: None,
    };
    let answer = host.query(stat).await;
    let (snapshot, entry) = answer.map_err(|refusal| design::sentence(&refusal))?;
    match (snapshot, entry.map(|entry| entry.node)) {
        (Some(BlobId::Sha256(snapshot)), Some(files_contract::Node::File { file, .. })) => {
            let stored = file_reads::whole(host, &file)
                .await
                .map_err(|error| design::sentence(&error))?;
            let same = stored.size == selected.size
                && stored.meta == selected.meta
                && file_reads::blobs(&stored) == selected.chunks;
            Ok(same.then_some(snapshot))
        }
        _ => Ok(None),
    }
}

async fn locate(standing: Host, once: Host, file: Attachment) -> Result<Option<Located>, Error> {
    let key = format!("attachment/{}/{}", abi::hex(&file.snapshot), file.path);
    let kept = view::store::get::<BlobId>(&once, &key).await.ok().flatten();
    let (id, reusable) = match kept {
        Some(id) => (Some(id), false),
        None => {
            let attached = conversations_contract::ask::Attached {
                path: file.path.clone(),
                snapshot: file.snapshot,
            };
            match standing.query(attached).await? {
                Some(id) => (Some(id), true),
                None => match at_its_snapshot(&once, &file).await {
                    Err(refusal) if refusal.code == program::code::NOT_FOUND => {
                        (at_the_head(&standing, &file).await?, false)
                    }
                    answer => (answer?, true),
                },
            }
        }
    };
    let Some(id) = id else {
        return Ok(None);
    };
    let held = file_reads::whole(&standing, &id).await?;
    let sealed = held.meta.contains_key(files_contract::sealed::WRAP);
    let keep = reusable && !sealed;
    if keep {
        view::store::set(&once, &key, Some(&id));
    }
    Ok(Some(Located {
        file: id,
        size: held.size,
        blobs: file_reads::blobs(&held),
        voice: Voice::in_meta(&held.meta),
    }))
}

async fn read_attachment(
    host: Host,
    file: Attachment,
    located: Located,
    shows: Shows,
) -> Result<Shown, Error> {
    let Located {
        file: id,
        size,
        blobs,
        voice,
    } = located;
    let preview = of_type(&file.content_type, &file.name, shows);
    let picture = match preview {
        Preview::Picture => view::pictures::picture_in_chunks(&host, &blobs, shows).await?,
        _ => None,
    };
    let snippet = matches!(preview, Preview::Text | Preview::Spec | Preview::Schema);
    let text = match (snippet, blobs.first()) {
        (true, Some(first)) => crate::snippets::text(&blob(&host, first).await?),
        _ => None,
    };
    let zipped = file.name.to_ascii_lowercase().ends_with(".zip");
    let site = match zipped {
        true => holds_a_site(&host, &id, size).await.unwrap_or(false),
        false => false,
    };
    Ok(Shown {
        chunks: Some(chunks(&blobs)),
        picture,
        site,
        text,
        voice,
    })
}

fn chunks(blobs: &[BlobId]) -> Vec<[u8; 32]> {
    (blobs.iter())
        .filter_map(|chunk| match chunk {
            BlobId::Sha256(digest) => Some(*digest),
            BlobId::Sha1(_) => None,
        })
        .collect()
}

async fn at_its_snapshot(host: &Host, file: &Attachment) -> Result<Option<BlobId>, Error> {
    let stat = files_contract::ask::Stat {
        path: file.path.clone(),
        at: Some(BlobId::Sha256(file.snapshot)),
    };
    let (_, entry) = host.query(stat).await?;
    Ok(match entry.map(|entry| entry.node) {
        Some(files_contract::Node::File { file, .. }) => Some(file),
        _ => None,
    })
}

async fn at_the_head(host: &Host, file: &Attachment) -> Result<Option<BlobId>, Error> {
    let paths = vec![file.path.clone()];
    let entries = host.query(files_contract::ask::Entries { paths }).await?;
    Ok(
        match entries.into_iter().flatten().next().map(|entry| entry.node) {
            Some(files_contract::NodeRow::File { file, .. }) => Some(file),
            _ => None,
        },
    )
}

async fn holds_a_site(host: &Host, file: &BlobId, size: u64) -> Result<bool, Error> {
    let Some(last) = size.checked_sub(END_RECORD_BYTES) else {
        return Ok(false);
    };
    let mut tail = file_reads::range(host, file, last, END_RECORD_BYTES).await?;
    if end_record(&tail).is_none() {
        let from = size.saturating_sub(END_RECORD_BYTES + COMMENT_MOST);
        tail = file_reads::range(host, file, from, size - from).await?;
    }
    let Some((offset, len)) = end_record(&tail).and_then(directory) else {
        return Ok(false);
    };
    let entries = file_reads::range(host, file, offset, len).await?;
    Ok(names_an_index_page(&entries))
}

fn end_record(tail: &[u8]) -> Option<&[u8]> {
    (0..tail.len().checked_sub(21)?).rev().find_map(|at| {
        let record = &tail[at..];
        let comment = usize::from(u16::from_le_bytes([record[20], record[21]]));
        let ends_the_file = record.starts_with(&END_RECORD) && record.len() == 22 + comment;
        ends_the_file.then_some(record)
    })
}

fn directory(record: &[u8]) -> Option<(u64, u64)> {
    let size = u32::from_le_bytes(record.get(12..16)?.try_into().ok()?);
    let offset = u32::from_le_bytes(record.get(16..20)?.try_into().ok()?);
    let zip64 = size == u32::MAX || offset == u32::MAX;
    (!zip64).then_some((u64::from(offset), u64::from(size)))
}

fn names_an_index_page(entries: &[u8]) -> bool {
    let mut rest = entries;
    while rest.starts_with(&DIRECTORY_ENTRY) {
        let field = |at: usize| {
            rest.get(at..at + 2)
                .map_or(0, |two| usize::from(u16::from_le_bytes([two[0], two[1]])))
        };
        let (name, extra, comment) = (field(28), field(30), field(32));
        if rest.get(46..46 + name) == Some(b"index.html".as_slice()) {
            return true;
        }
        rest = rest.get(46 + name + extra + comment..).unwrap_or_default();
    }
    false
}

pub(crate) async fn blob(host: &Host, id: &BlobId) -> Result<Vec<u8>, Error> {
    let bytes = host.ask::<BlobGet>(view::pictures::blob_get_id(id)).await?;
    bytes.ok_or_else(|| view::host::malformed(words::NOT_THERE.into()))
}
