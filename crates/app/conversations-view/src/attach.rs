//! A draft's files as they go up (picked, pasted or dropped; put, then committed to files under the
//! draft's message, landed once a block holds them), and the files messages carry, read by the file
//! object chat holds for each, else by its path and snapshot: each one's chunks to save, its picture.
pub(crate) mod gallery;

pub(crate) use view::pictures::Picture;

use conversations_contract::Block;
use conversations_contract::message::Attachment;
use files_contract::{BlobId, Change, Content};
use futures::StreamExt;
use view::file_preview::{Preview, Shows, of_type};
use view::prelude::*;

use crate::composer::{Attaching, Target, Upload, attachments, editor_id};
use crate::seals::Seal;
use crate::{Conversation, Pane, words};

#[derive(Clone, Default)]
pub(crate) struct Shown {
    pub(crate) chunks: Option<Vec<[u8; 32]>>,
    pub(crate) picture: Option<Picture>,
    pub(crate) site: bool,
    pub(crate) text: Option<String>,
}

const END_RECORD: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const DIRECTORY_ENTRY: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
const END_RECORD_BYTES: u64 = 22;
const COMMENT_MOST: u64 = u16::MAX as u64;

pub(crate) type FileKey = (String, [u8; 32]);

type Filing = (u64, String, String, files_contract::FileObj);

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
            let change = files_contract::FileObj {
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
    ReadingAgain,
    Retrying,
    Refused,
}

// What a tile of a message's gallery shows.
#[derive(Debug, PartialEq)]
pub(crate) enum Tile<'a> {
    Picture(&'a Picture),
    Video(SaveFile),
    Opening,
    Missing,
    Failed,
    NoPicture,
}

#[derive(Default)]
pub(crate) struct FileChanges {
    seen: Option<BlobId>,
    diff: Option<view::Task<()>>,
    again: bool,
}

enum Found {
    Shown(Shown),
    Absent(Option<BlobId>),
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
    pub(crate) file: SaveFile,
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

#[derive(Clone)]
pub(crate) enum Enlarged {
    Gallery(gallery::Gallery),
    Face { account: u64, name: String },
}

pub(crate) fn release(file: Option<u64>, cx: &mut Context<Conversation>) {
    if let Some(file) = file {
        cx.host().notify::<FileRelease>(vec![file]);
    }
}

fn release_all(files: &[Picked], cx: &mut Context<Conversation>) {
    if !files.is_empty() {
        cx.host()
            .notify::<FileRelease>(files.iter().map(|file| file.file).collect());
    }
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
        let posts = matches!(target, Target::Post { .. });
        let drafted = posts && self.drafts.contains_key(&target.key());
        if !drafted {
            return release_all(&files, cx);
        }
        match self.seal_wanted(target.channel(), cx) {
            Seal::Unknown => return self.picked_before_the_seal(target, files),
            Seal::Sealed => {
                return self.refuse_files(target, &files, words::SEALED_NO_FILES, cx);
            }
            Seal::Open => {}
        }
        let Some(draft) = self.drafts.get_mut(&target.key()) else {
            return release_all(&files, cx);
        };
        let attached: Vec<_> = files.into_iter().map(|file| draft.attach(file)).collect();
        for (id, file, size) in attached {
            self.put(target, id, file, size, cx);
        }
        self.advance(target, cx);
        cx.notify();
    }

    pub(crate) fn refuse_files(
        &mut self,
        target: &Target,
        files: &[Picked],
        why: &str,
        cx: &mut Context<Self>,
    ) {
        release_all(files, cx);
        self.say(target, why.to_owned(), cx);
    }

    fn put(&mut self, target: &Target, id: u64, file: u64, size: u64, cx: &mut Context<Self>) {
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
                release(file.file.take(), cx);
            }
            Err(refusal) => {
                file.fail(design::sentence(&refusal));
                release(file.file.take(), cx);
            }
        }
        self.advance(target, cx);
        cx.notify();
    }

    pub(crate) fn advance(&mut self, target: &Target, cx: &mut Context<Self>) {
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
        let unnamed = draft
            .waiting
            .iter()
            .filter(|post| post.here && post.message_id.is_none())
            .flat_map(|post| &post.files);
        let next = unnamed
            .chain(
                draft
                    .attachments
                    .iter()
                    .filter(|_| draft.message_id.is_none()),
            )
            .find(|file| matches!(file.upload, Upload::Putting { .. } | Upload::Held(_)))
            .map(|file| file.id)
            .filter(|_| !draft.minting);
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
            self.dispatch_post(attempt, cx);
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
        let owns = |files: &[Attaching]| files.iter().any(|file| file.id == request);
        let recipient = match draft.waiting.iter_mut().find(|post| owns(&post.files)) {
            Some(post) => Some((&mut post.message_id, &mut post.files)),
            None if owns(&draft.attachments) => {
                draft.filed.clear();
                Some((&mut draft.message_id, &mut draft.attachments))
            }
            None => None,
        };
        if let Some((message, files)) = recipient.filter(|(message, _)| message.is_none()) {
            match minted {
                Ok(id) => *message = Some(id),
                Err(refusal) => {
                    let why = design::sentence(&refusal);
                    for file in files
                        .iter_mut()
                        .filter(|f| matches!(f.upload, Upload::Putting { .. } | Upload::Held(_)))
                    {
                        file.fail(why.clone());
                        release(file.file.take(), cx);
                        self.uploads.remove(&(key.clone(), file.id));
                    }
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
        selected: files_contract::FileObj,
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
            let mut moved = host.changes(files_contract::PROGRAM, &[&files_contract::tables::HEAD]);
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
            let _ = this.update(cx, |chat, cx| chat.committed(&on, id, path, landed, cx));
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
                    Ok(snapshot) => Upload::Landed(Attachment {
                        path,
                        snapshot,
                        name: file.name.clone(),
                        size: file.size,
                        content_type: file.content_type.clone(),
                    }),
                    Err(why) => Upload::Failed(why),
                };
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

    pub(crate) fn filed_for(&self, pane: Pane, seq: u64) -> Vec<Attachment> {
        let messages = self.messages(pane);
        let Some(message) = messages.iter().find(|message| message.seq == seq) else {
            return Vec::new();
        };
        let held = self.kept_files(pane, seq);
        crate::composer::attachments::filed_for(&self.room_id(), &message.id, &held)
    }

    pub(crate) fn settle_files(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else {
            self.drop_unread_files(|_| false);
            self.follow_unread(cx);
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
            });
        let drafted = self
            .drafts
            .values()
            .flat_map(|draft| draft.attachments.iter())
            .filter(|file| file.is_picture(shows))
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
        let expanded = !unread.is_empty() && self.file_changes.diff.is_some();
        for file in unread {
            self.read_file(file, cx);
        }
        if expanded {
            self.diff_unread(cx);
        }
        self.follow_unread(cx);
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
            (Some(Unread::Failed | Unread::Refused), _) => Tile::Failed,
            (Some(Unread::Reading | Unread::ReadingAgain | Unread::Retrying), _) => Tile::Opening,
            (None, None) => Tile::Opening,
            (None, Some(_)) => Tile::NoPicture,
        }
    }

    pub(crate) fn forget_files(&mut self) {
        self.file_reads.clear();
        self.unread_files.clear();
        self.shown_files.clear();
        self.files_moved = None;
        self.file_changes = FileChanges::default();
    }

    fn drop_unread_files(&mut self, keep: impl Fn(&FileKey) -> bool) {
        let dropped: Vec<FileKey> = (self.unread_files.keys())
            .filter(|key| !keep(key))
            .cloned()
            .collect();
        for key in dropped {
            self.file_reads.remove(&key);
            self.unread_files.remove(&key);
            self.shown_files.remove(&key);
        }
        if self.unread_files.is_empty() {
            self.file_changes = FileChanges::default();
        }
    }

    fn read_file(&mut self, file: Attachment, cx: &mut Context<Self>) {
        let key = (file.path.clone(), file.snapshot);
        let Some(shows) = self.shows else {
            return;
        };
        self.unread_files
            .insert(key.clone(), (file.clone(), Unread::Reading));
        let host = cx.host();
        let reading = key.clone();
        let task = cx.spawn(async move |this, cx| {
            let found = read_attachment(host, &file, shows, |chunks| {
                let _ = this.update(cx, |chat, cx| {
                    chat.shown_files.entry(key.clone()).or_default().chunks = Some(chunks);
                    cx.notify();
                });
            })
            .await;
            let _ = this.update(cx, |chat, cx| {
                chat.file_reads.remove(&key);
                if let Some((file, was)) = chat.unread_files.remove(&key) {
                    chat.file_landed(key, file, was, found, cx);
                }
            });
        });
        self.file_reads.insert(reading, task);
    }

    fn file_landed(
        &mut self,
        key: FileKey,
        file: Attachment,
        was: Unread,
        found: Result<Found, Error>,
        cx: &mut Context<Self>,
    ) {
        let now = match found {
            Ok(Found::Shown(shown)) => {
                self.shown_files.insert(key.clone(), shown);
                None
            }
            Ok(Found::Absent(at)) => {
                self.file_changes.seen = self.file_changes.seen.or(at);
                Some(Unread::Absent)
            }
            Err(_) => Some(match was {
                Unread::Retrying => Unread::Refused,
                _ => Unread::Failed,
            }),
        };
        match (now, was) {
            (Some(_), Unread::ReadingAgain) => self.read_file(file, cx),
            (Some(now), _) => {
                self.unread_files.insert(key, (file, now));
            }
            (None, _) => {}
        }
        self.follow_unread(cx);
        cx.notify();
    }

    fn follow_unread(&mut self, cx: &mut Context<Self>) {
        if self.unread_files.is_empty() {
            self.files_moved = None;
            self.file_changes = FileChanges::default();
            return;
        }
        if self.files_moved.is_some() {
            return;
        }
        let commits: &[&dyn program::Reads] = &[&files_contract::tables::HEAD];
        let follow =
            cx.follow_reads::<files_contract::Contract>(commits, |chat, change, cx| match change {
                Ok(Some(_)) => chat.files_block(cx),
                Ok(None) => chat.files_reopened(cx),
                Err(refusal) => cx.log_refused(words::FILES_MOVED, &refusal),
            });
        self.files_moved = Some(follow);
    }

    fn files_block(&mut self, cx: &mut Context<Self>) {
        let failed: Vec<Attachment> = self
            .unread_files
            .values()
            .filter(|(_, unread)| *unread == Unread::Failed)
            .map(|(file, _)| file.clone())
            .collect();
        if !failed.is_empty() {
            cx.notify();
        }
        for file in failed {
            let key = (file.path.clone(), file.snapshot);
            self.read_file(file, cx);
            if let Some((_, unread)) = self.unread_files.get_mut(&key) {
                *unread = Unread::Retrying;
            }
        }
        if self.file_changes.seen.is_none() {
            return self.read_again(false, cx);
        }
        match self.file_changes.diff {
            Some(_) => self.file_changes.again = true,
            None => self.diff_unread(cx),
        }
    }

    fn files_reopened(&mut self, cx: &mut Context<Self>) {
        self.file_changes = FileChanges::default();
        self.read_again(true, cx);
    }

    fn read_again(&mut self, refused_too: bool, cx: &mut Context<Self>) {
        let again: Vec<Attachment> = self
            .unread_files
            .values_mut()
            .filter_map(|(file, unread)| match *unread {
                Unread::Reading | Unread::ReadingAgain => {
                    *unread = Unread::ReadingAgain;
                    None
                }
                Unread::Retrying if refused_too => {
                    *unread = Unread::ReadingAgain;
                    None
                }
                Unread::Absent => Some(file.clone()),
                Unread::Failed | Unread::Refused if refused_too => Some(file.clone()),
                Unread::Retrying | Unread::Failed | Unread::Refused => None,
            })
            .collect();
        if !again.is_empty() {
            cx.notify();
        }
        for file in again {
            self.read_file(file, cx);
        }
    }

    fn diff_unread(&mut self, cx: &mut Context<Self>) {
        let Some(from) = self.file_changes.seen else {
            return;
        };
        let waiting: Vec<&str> = self
            .unread_files
            .iter()
            .filter(|(_, (_, unread))| !matches!(unread, Unread::Failed | Unread::Refused))
            .map(|((path, _), _)| path.as_str())
            .collect();
        if waiting.is_empty() {
            return;
        }
        let prefix = folder_of(&waiting);
        self.file_changes.again = false;
        let host = cx.host();
        self.file_changes.diff = Some(cx.spawn(async move |this, cx| {
            let touched = async {
                let Some(head) = host.query(files_contract::ask::Head).await? else {
                    return Ok((from, Vec::new()));
                };
                let diff = files_contract::ask::Diff {
                    from,
                    to: head.id,
                    prefix,
                };
                let written = host.query(diff).await?;
                let paths = written.into_iter().map(|entry| entry.path).collect();
                Ok::<_, Error>((head.id, paths))
            }
            .await;
            let _ = this.update(cx, |chat, cx| chat.diffed(touched, cx));
        }));
    }

    fn diffed(&mut self, touched: Result<(BlobId, Vec<String>), Error>, cx: &mut Context<Self>) {
        self.file_changes.diff = None;
        match touched {
            Ok((head, paths)) => {
                self.file_changes.seen = Some(head);
                let mut again = Vec::new();
                for ((path, _), (file, unread)) in self.unread_files.iter_mut() {
                    if !paths.contains(path) {
                        continue;
                    }
                    match *unread {
                        Unread::Reading => *unread = Unread::ReadingAgain,
                        Unread::Absent => again.push(file.clone()),
                        Unread::ReadingAgain
                        | Unread::Failed
                        | Unread::Retrying
                        | Unread::Refused => {}
                    }
                }
                if !again.is_empty() {
                    cx.notify();
                }
                for file in again {
                    self.read_file(file, cx);
                }
            }
            Err(refusal) => cx.log_refused(words::FILES_MOVED, &refusal),
        }
        if self.file_changes.again {
            self.diff_unread(cx);
        }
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
        self.sound_refused = None;
        self.watching = None;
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
        let file = SaveFile {
            name: file.name.clone(),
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
        self.playing = None;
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

async fn held_at(
    host: &Host,
    path: &str,
    selected: &files_contract::FileObj,
) -> Result<Option<[u8; 32]>, String> {
    let stat = files_contract::ask::Stat {
        path: path.to_owned(),
        at: None,
    };
    let answer = host.query(stat).await;
    let (snapshot, entry) = answer.map_err(|refusal| design::sentence(&refusal))?;
    match (snapshot, entry.map(|entry| entry.node)) {
        (Some(BlobId::Sha256(snapshot)), Some(files_contract::Node::File { file, .. })) => {
            let stored = file_object(host, &file)
                .await
                .map_err(|error| design::sentence(&error))?;
            Ok((stored == *selected).then_some(snapshot))
        }
        _ => Ok(None),
    }
}

fn folder_of(paths: &[&str]) -> String {
    let mut folder: &str = paths.first().copied().unwrap_or_default();
    for path in paths {
        let shared = folder
            .bytes()
            .zip(path.bytes())
            .take_while(|(one, other)| one == other)
            .count();
        let cut = folder.as_bytes()[..shared]
            .iter()
            .rposition(|byte| *byte == b'/');
        folder = &folder[..cut.map_or(0, |at| at + 1)];
    }
    folder.to_owned()
}

async fn read_attachment(
    host: Host,
    file: &Attachment,
    shows: Shows,
    mut metadata: impl FnMut(Vec<[u8; 32]>),
) -> Result<Found, Error> {
    let key = format!("attachment/{}/{}", abi::hex(&file.snapshot), file.path);
    let object = match view::store::get::<BlobId>(&host, &key).await {
        Ok(Some(id)) => file_object(&host, &id).await?,
        _ => {
            let recorded = Some(BlobId::Sha256(file.snapshot));
            let asked = conversations_contract::ask::Attached {
                path: file.path.clone(),
                snapshot: file.snapshot,
            };
            let (at, id) = match host.query(asked).await? {
                Some(id) => (recorded, Some(id)),
                None => named_at(&host, file).await?,
            };
            let Some(id) = id else {
                return Ok(Found::Absent(at));
            };
            let object = file_object(&host, &id).await?;
            let reusable =
                at == recorded && !object.meta.contains_key(files_contract::sealed::WRAP);
            if reusable {
                view::store::set(&host, &key, Some(&id));
            }
            object
        }
    };
    let chunks: Vec<_> = object
        .chunks
        .iter()
        .filter_map(|chunk| match chunk {
            BlobId::Sha256(digest) => Some(*digest),
            BlobId::Sha1(_) => None,
        })
        .collect();
    let preview = view::file_preview::of_type(&file.content_type, &file.name, shows);
    let drawn = preview == Preview::Picture;
    if drawn {
        metadata(chunks.clone());
    }
    let picture = match drawn {
        true => view::pictures::picture_in_chunks(&host, &object.chunks, shows).await?,
        false => None,
    };
    let snippet = matches!(preview, Preview::Text | Preview::Spec | Preview::Schema);
    let text = match (snippet, object.chunks.first()) {
        (true, Some(first)) => crate::snippets::text(&blob(&host, first).await?),
        _ => None,
    };
    let zipped = file.name.to_ascii_lowercase().ends_with(".zip");
    let site = match zipped {
        true => holds_a_site(&host, &object).await.unwrap_or(false),
        false => false,
    };
    Ok(Found::Shown(Shown {
        chunks: Some(chunks),
        picture,
        site,
        text,
    }))
}

async fn file_object(host: &Host, id: &BlobId) -> Result<files_contract::FileObj, Error> {
    abi::decode(&blob(host, id).await?).map_err(|refusal| view::host::malformed(refusal.sentence))
}

async fn named_at(
    host: &Host,
    file: &Attachment,
) -> Result<(Option<BlobId>, Option<BlobId>), Error> {
    let stat = |at| files_contract::ask::Stat {
        path: file.path.clone(),
        at,
    };
    let recorded = Some(BlobId::Sha256(file.snapshot));
    let (at, entry) = match host.query(stat(recorded)).await {
        Err(refusal) if refusal.code == program::code::NOT_FOUND => host.query(stat(None)).await?,
        answer => answer?,
    };
    let object = match entry.map(|entry| entry.node) {
        Some(files_contract::Node::File { file, .. }) => Some(file),
        _ => None,
    };
    Ok((at, object))
}

async fn range(
    host: &Host,
    object: &files_contract::FileObj,
    offset: u64,
    len: u64,
) -> Result<Vec<u8>, Error> {
    let pieces = (object.pieces(offset, len))
        .map_err(|index| view::host::malformed(format!("the file lacks chunk {index}")))?;
    let pieces = (pieces.into_iter()).map(|piece| (piece.chunk, piece.within, piece.take));
    view::pictures::read_pieces(host, pieces).await
}

async fn holds_a_site(host: &Host, object: &files_contract::FileObj) -> Result<bool, Error> {
    let Some(last) = object.size.checked_sub(END_RECORD_BYTES) else {
        return Ok(false);
    };
    let mut tail = range(host, object, last, END_RECORD_BYTES).await?;
    if end_record(&tail).is_none() {
        let from = object.size.saturating_sub(END_RECORD_BYTES + COMMENT_MOST);
        tail = range(host, object, from, object.size - from).await?;
    }
    let Some((offset, size)) = end_record(&tail).and_then(directory) else {
        return Ok(false);
    };
    let entries = range(host, object, offset, size).await?;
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
