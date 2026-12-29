//! A draft's files as they go up (picked, pasted, dropped, or attached again with their bytes up
//! already; put, then committed to files under the draft's message, or in a sealed place put sealed and
//! kept by conversations for it), and how a file a message carries is read: by the file object
//! conversations holds for it, else by its path and snapshot, and a sealed message's by what the
//! message says opens it, which the host does (`blob.unseal`).
pub(crate) mod files;
pub(crate) mod gallery;
pub(crate) mod line;
pub(crate) mod picking;

use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) use view::pictures::Picture;

use conversations_contract::message::Attachment;
use conversations_contract::{Block, KeptFile, SealedFile};
use file_reads::picked::only_names;
use files_contract::{BlobId, Change, Content};
use futures::StreamExt;
use seal::segments;
use view::file_preview::{Preview, Shows, drawn_format, of_type};
use view::picture::picture_size;
use view::pictures::blob_get_id;
use view::prelude::*;

use crate::composer::attachments::{Kept, Sealing};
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
    pub(crate) locked: Locked,
}

/// Whether the network holds a file's bytes sealed, and whose the key to them is.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Locked {
    #[default]
    No,
    /// A sealed folder's: only the file's own meta has the key.
    ByItsFolder,
    ByItsMessage(SealedFile),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drawing {
    pub(crate) from: DrawnFrom,
    pub(crate) size: (u32, u32),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DrawnFrom {
    /// The photo this device sends, while its file goes up.
    Photo(Arc<Image>),
    /// The blobs its file is in, and the photo that stands until they are here, where this device
    /// sent one.
    File(Vec<String>, Option<Arc<Image>>),
}

pub(crate) fn files_of(blocks: &[Block]) -> Vec<Attachment> {
    conversations_contract::every_block(blocks)
        .filter_map(|block| match block {
            Block::Attachment(file) => Some(file.clone()),
            _ => None,
        })
        .collect()
}

/// A file on its way into a draft: one the host holds, or one a message has, whose bytes are up
/// already.
#[derive(Clone, Debug)]
pub(crate) enum Incoming {
    Held(Picked, Option<Voice>),
    Kept(Kept),
}

impl Incoming {
    // what is said or taken from a message is pressed on this screen, so its draft may be new
    fn begins_a_draft(&self) -> bool {
        match self {
            Incoming::Held(_, voice) => voice.is_some(),
            Incoming::Kept(_) => true,
        }
    }

    fn was_sealed(&self) -> Option<bool> {
        match self {
            Incoming::Held(..) => None,
            Incoming::Kept(kept) => Some(kept.sealed.is_some()),
        }
    }

    fn picked(&self) -> Option<&Picked> {
        match self {
            Incoming::Held(picked, _) => Some(picked),
            Incoming::Kept(_) => None,
        }
    }
}

const END_RECORD: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const DIRECTORY_ENTRY: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
const END_RECORD_BYTES: u64 = 22;
const COMMENT_MOST: u64 = u16::MAX as u64;

pub(crate) type FileKey = (String, [u8; 32]);

pub(crate) fn key_of(file: &Attachment) -> FileKey {
    (file.path.clone(), file.snapshot)
}

type Filing = (u64, String, Standing);

/// What a draft's file stands on once its chunks are up, until its message does.
#[derive(Clone, Debug)]
enum Standing {
    Filed(String, Selected),
    Kept(String, SealedFile),
}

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
            let standing = match &mut file.sealing {
                Sealing::Done(kept) => {
                    let kept_as = kept.kept_as.get_or_insert_with(|| message.to_owned());
                    Standing::Kept(kept_as.clone(), kept.file.clone())
                }
                Sealing::No | Sealing::UnderWay => {
                    let path = attachments::path(channel, message, &file.name);
                    let change = Selected {
                        meta: attachments::meta(channel, message, uploader, file),
                        size: file.size,
                        chunks: chunks.iter().copied().map(BlobId::Sha256).collect(),
                    };
                    Standing::Filed(path, change)
                }
            };
            file.upload = Upload::Committing;
            Some((file.id, file.name.clone(), standing))
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unread {
    Absent,
    Failed,
    Reading,
}

// What a tile of a message's gallery shows of a file it draws no picture of.
#[derive(Debug, PartialEq)]
pub(crate) enum Tile {
    Video(VideoFile),
    Opening,
    Missing,
    Failed,
    NoPicture,
}

impl Tile {
    pub(crate) fn said(&self) -> Option<Words> {
        match self {
            Self::Opening => Some(words::OPENING),
            Self::Missing => Some(words::FILE_MISSING),
            Self::Failed => Some(words::FILE_FAILED),
            Self::Video(_) | Self::NoPicture => None,
        }
    }
}

/// The object an attachment is kept as in files, where it is, and the blobs its bytes are in.
#[derive(Clone, Debug, PartialEq)]
struct Located {
    file: Option<BlobId>,
    size: u64,
    blobs: Vec<BlobId>,
    voice: Option<Voice>,
    locked: Locked,
}

pub(crate) struct Opening {
    pub(crate) key: FileKey,
    at: Spot,
    _asked: view::Task<()>,
}

type Spot = Option<String>;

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
    Gallery(view::Entity<gallery::Gallery>),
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

/// A file whose message has left fails with its message, which says it (`Conversation::project`).
fn tells_it_did_not_go_up(file: &Attaching, cx: &Context<Conversation>) {
    if file.failed().is_some() & !file.sent {
        cx.haptic(Haptic::Failed);
    }
}

fn release_all(files: &[Picked], cx: &mut Context<Conversation>) {
    if !files.is_empty() {
        cx.host()
            .notify::<FileRelease>(files.iter().map(|file| file.file).collect());
    }
}

fn release_incoming(files: &[Incoming], cx: &mut Context<Conversation>) {
    let files: Vec<Picked> = files.iter().filter_map(Incoming::picked).cloned().collect();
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
            let mut files = match answer {
                Ok(files) => files,
                Err(refusal) => {
                    chat.notice = design::sentence(&refusal);
                    return cx.notify();
                }
            };
            let Some(picked) = files.pop() else {
                return;
            };
            release_all(&files, cx);
            let selected = chat.drafts.get_mut(&attempt.key).and_then(|mut draft| {
                let draft = &mut *draft;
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
                file.again = None;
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
        self.picks_for = Some(target.key());
        let landed = cx.land(ask, move |chat, picked, cx| {
            chat.picks_for = None;
            match picked {
                Ok(files) => chat.attach(&target, files, cx),
                Err(refusal) => chat.say(&target, design::sentence(&refusal)),
            }
            cx.notify();
        });
        landed.detach();
        cx.notify();
    }

    pub(crate) fn paste(&mut self, target: Target, cx: &mut Context<Self>) {
        let ask = cx.host().ask::<ClipboardFiles>(());
        cx.spawn(async move |this, cx| {
            let pasted = ask.await;
            let _ = this.update_in(cx, |chat, window, cx| match pasted {
                Ok(pasted) => chat.pasted(&target, pasted, window, cx),
                Err(refusal) => chat.say(&target, design::sentence(&refusal)),
            });
        })
        .detach();
    }

    /// Words win over a picture that came with them, but for those that only name the files.
    fn pasted(
        &mut self,
        target: &Target,
        pasted: Pasted,
        window: &mut view::Window,
        cx: &mut Context<Self>,
    ) {
        let names: Vec<&str> = (pasted.files.iter())
            .map(|file| file.name.as_str())
            .collect();
        let is_files = !names.is_empty() && only_names(&pasted.text, &names);
        if matches!(target, Target::Post { .. }) && is_files {
            return self.attach(target, pasted.files, cx);
        }
        release_all(&pasted.files, cx);
        let key = target.key();
        let blocks = conversations_contract::parse_message(pasted.text.trim());
        let writes_code = (self.drafts.get(&key)).is_some_and(|draft| draft.field.writes_code());
        let may_quote = matches!(target, Target::Post { .. }) && !writes_code;
        let pasted_quote = may_quote && blocks.len() == 1;
        let quoted = pasted_quote
            .then(|| {
                let chain = &self.session.chain_id;
                crate::links::quoted_reference(chain, &self.stored, &blocks[0])
            })
            .flatten();
        if let Some((link, _)) = quoted {
            let mut draft = self.drafts.entry(&key, cx);
            draft.quote = Some(link);
            draft.quote_preview = None;
            return;
        }
        let edit = self
            .drafts
            .get(&key)
            .and_then(|draft| draft.field.paste(editor_id(&key), &pasted.text));
        if let Some(edit) = edit {
            window.dispatch(edit);
        }
    }

    fn say(&self, target: &Target, said: String) {
        if let Some(mut draft) = self.drafts.get_mut(&target.key()) {
            draft.note = said;
        }
    }

    pub(crate) fn attach(&mut self, target: &Target, files: Vec<Picked>, cx: &mut Context<Self>) {
        let held = files.into_iter().map(|file| Incoming::Held(file, None));
        self.take_in(target, held.collect(), cx);
    }

    pub(crate) fn take_in(
        &mut self,
        target: &Target,
        files: Vec<Incoming>,
        cx: &mut Context<Self>,
    ) {
        let posts = matches!(target, Target::Post { .. });
        let begins_a_draft = files.iter().any(Incoming::begins_a_draft);
        if !posts {
            return release_incoming(&files, cx);
        }
        if begins_a_draft {
            self.drafts.entry(&target.key(), cx);
        }
        if !self.drafts.contains_key(&target.key()) {
            return release_incoming(&files, cx);
        }
        let seal = self.seal_wanted(target.channel(), cx);
        if seal == Seal::Unknown {
            return self.picked_before_the_seal(target, files);
        }
        let is_sealed = seal == Seal::Sealed;
        let sent_otherwise = files
            .iter()
            .any(|file| file.was_sealed() == Some(!is_sealed));
        let refused = match sent_otherwise {
            true => Some(words::SEAL_CHANGED.to_owned()),
            false => self.no_files_sealed().filter(|_| is_sealed),
        };
        if let Some(why) = refused {
            return self.refuse_files(target, &files, &why, cx);
        }
        let Some(mut draft) = self.drafts.get_mut(&target.key()) else {
            return release_incoming(&files, cx);
        };
        let mut goes_up = Vec::new();
        for file in files {
            match file {
                Incoming::Held(picked, voice) => goes_up.push(draft.attach(picked, voice)),
                Incoming::Kept(kept) => draft.attach_again(kept),
            }
        }
        drop(draft);
        for (id, file, size) in goes_up {
            self.read_photo(target, id, file, size, cx);
            self.put(target, id, file, size, cx);
        }
        self.post_what_waited(&target.key(), cx);
        self.advance(target, cx);
    }

    pub(crate) fn refuse_files(
        &mut self,
        target: &Target,
        files: &[Incoming],
        why: &str,
        cx: &mut Context<Self>,
    ) {
        release_incoming(files, cx);
        if let Some(mut draft) = self.drafts.get_mut(&target.key()) {
            draft.give_back_what_waits();
        }
        self.say(target, why.to_owned());
    }

    fn read_photo(
        &mut self,
        target: &Target,
        id: u64,
        file: u64,
        size: u64,
        cx: &mut Context<Self>,
    ) {
        let shows = self.files().shows.unwrap_or_default();
        let key = target.key();
        let is_picture = self.drafts.get(&key).is_some_and(|draft| {
            let mut files = draft.attachments.iter();
            files.any(|file| file.id == id && file.is_picture(shows))
        });
        if !is_picture {
            return;
        }
        let read = cx.host().ask::<FileRead>(ReadFile {
            file,
            offset: 0,
            len: size,
        });
        cx.land(read, move |chat, read, _| {
            let bytes = read.unwrap_or_default();
            let mut draft = chat.drafts.get_mut(&key);
            let Some(attached) = draft.as_mut().and_then(|draft| draft.file_mut(id)) else {
                return;
            };
            attached.photo = view::picture::format_of(&bytes)
                .map(|format| Arc::new(Image::from_bytes(format, bytes)));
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
        let goes_sealed = self.sealed(target.channel());
        if let Some(mut draft) = self.drafts.get_mut(&target.key())
            && let Some(file) = draft.file_mut(id)
        {
            file.sealing = match goes_sealed {
                true => Sealing::UnderWay,
                false => Sealing::No,
            };
        }
        if goes_sealed {
            return self.put_sealed(target, id, (file, size), cx);
        }
        if size == 0 {
            return self.putting(target, id, Ok(Putting::Held(Vec::new())), cx);
        }
        let blobs = file_reads::picked::chunks(file, size);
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

    fn put_sealed(
        &mut self,
        target: &Target,
        id: u64,
        (file, size): (u64, u64),
        cx: &mut Context<Self>,
    ) {
        let on = target.clone();
        let task = cx.spawn(async move |this, cx| {
            let host = cx.host();
            let sent = |sent| {
                let _ = this.update(cx, |chat, cx| {
                    chat.putting(&on, id, Ok(Putting::Sent(sent)), cx);
                });
            };
            let up = goes_up_sealed(&host, file, size, sent).await;
            let _ = this.update(cx, |chat, cx| chat.went_up_sealed(&on, id, up, cx));
        });
        self.uploads.insert((target.key(), id), task);
    }

    fn went_up_sealed(
        &mut self,
        target: &Target,
        id: u64,
        up: Result<([u8; 32], Vec<[u8; 32]>), Error>,
        cx: &mut Context<Self>,
    ) {
        let up = up.map(|(key, chunks)| {
            if let Some(mut draft) = self.drafts.get_mut(&target.key())
                && let Some(file) = draft.file_mut(id)
            {
                let sealed = SealedFile {
                    key,
                    chunks: chunks.clone(),
                    meta: file.voice.iter().flat_map(Voice::meta).collect(),
                };
                file.sealing = Sealing::Done(sealed.into());
            }
            Putting::Held(chunks)
        });
        self.putting(target, id, up, cx);
    }

    fn putting(
        &mut self,
        target: &Target,
        id: u64,
        item: Result<Putting, Error>,
        cx: &mut Context<Self>,
    ) {
        let mut draft = self.drafts.get_mut(&target.key());
        let file = draft.as_mut().and_then(|draft| draft.file_mut(id));
        let Some(file) = file.filter(|file| matches!(file.upload, Upload::Putting { .. })) else {
            return;
        };
        let is_going = matches!(item, Ok(Putting::Sent(_)));
        match item {
            Ok(Putting::Sent(sent)) => file.upload = Upload::Putting { sent },
            Ok(Putting::Held(chunks)) => {
                file.upload = Upload::Held(chunks);
                release(file.given_back(), cx);
            }
            Err(refusal) => {
                file.fail(design::sentence(&refusal));
                tells_it_did_not_go_up(file, cx);
                release(file.given_back(), cx);
            }
        }
        drop(draft);
        if !is_going {
            self.advance(target, cx);
        }
    }

    pub(crate) fn advance(&mut self, target: &Target, cx: &mut Context<Self>) {
        self.name_posts(target, cx);
        let uploader = self.my_account();
        let key = target.key();
        let files_leave = (self.drafts.get(&key)).is_some_and(|draft| draft.files_leave());
        if files_leave {
            match self.seal_wanted(target.channel(), cx) {
                Seal::Unknown => return self.project(cx),
                Seal::Sealed | Seal::Open => self.drop_files_of_another_seal(target, cx),
            }
        }
        let Some(mut held_draft) = self.drafts.get_mut(&key) else {
            return;
        };
        let draft = &mut *held_draft;
        let is_unnamed = draft.message_id.is_none() && !draft.minting;
        let mut files = draft.attachments.iter().filter(|_| is_unnamed);
        let next = files.find(|file| file.is_unfinished()).map(|file| file.id);
        if let Some(request) = next {
            draft.minting = true;
            let ask = cx.host().fresh_id("message");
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
        drop(held_draft);
        for (id, name, standing) in commits {
            match standing {
                Standing::Filed(path, change) => {
                    self.commit(target, id, path, change, words::attached(&name), cx);
                }
                Standing::Kept(kept_as, file) => self.keep_sealed(target, id, kept_as, file, cx),
            }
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
        let Some(mut held_draft) = self.drafts.get_mut(&key) else {
            return;
        };
        let draft = &mut *held_draft;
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
        drop(held_draft);
        self.advance(target, cx);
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
        let ask = (cx.host().unfelt()).ask::<Submit<files_contract::Contract>>(op);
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
                chat.committed(&on, id, Standing::Filed(path, selected), landed, cx);
            });
        })
        .detach();
    }

    fn keep_sealed(
        &mut self,
        target: &Target,
        id: u64,
        kept_as: String,
        file: SealedFile,
        cx: &mut Context<Self>,
    ) {
        let op = conversations_contract::Op::KeepFile {
            kept_as: kept_as.clone(),
            chunks: file.chunks.clone(),
        };
        let (host, unsealing, landed) = (cx.host().unfelt(), unsealing(&file), file.id());
        let kept = async move {
            (host.ask::<BlobUnseal>(unsealing).await)
                .map_err(|refusal| design::sentence(&refusal))?;
            let answer = host
                .ask::<Submit<conversations_contract::Contract>>(op)
                .await;
            let ended = host.ended(conversations_contract::PROGRAM, answer).await;
            design::ended(&ended).map_or(Ok(landed), Err)
        };
        let on = target.clone();
        cx.hear(kept, move |chat, landed, cx| {
            chat.committed(&on, id, Standing::Kept(kept_as, file), landed, cx);
        })
        .detach();
    }

    fn committed(
        &mut self,
        target: &Target,
        id: u64,
        standing: Standing,
        landed: Result<[u8; 32], String>,
        cx: &mut Context<Self>,
    ) {
        let shows = self.files().shows.unwrap_or_default();
        let mut draft = self.drafts.get_mut(&target.key());
        let file = draft.as_mut().and_then(|draft| draft.file_mut(id));
        let mut read_already = None;
        let mut put_here = None;
        let left = match file {
            Some(file) if !matches!(file.upload, Upload::Committing) => return,
            Some(file) => {
                file.upload = match landed {
                    Ok(snapshot) => {
                        release(file.file.take(), cx);
                        let (name, content_type) = (file.name.clone(), file.content_type.clone());
                        Upload::Landed(match &standing {
                            Standing::Filed(path, _) => Attachment {
                                path: path.clone(),
                                snapshot,
                                name,
                                size: file.size,
                                content_type,
                            },
                            Standing::Kept(_, sealed) => {
                                sealed.attached(name, file.size, content_type)
                            }
                        })
                    }
                    Err(why) => Upload::Failed(why),
                };
                tells_it_did_not_go_up(file, cx);
                put_here = (file.landed())
                    .zip(put_from_here(file, &standing, shows))
                    .map(|(landed, shown)| (key_of(landed), shown));
                read_already = (file.again.as_ref())
                    .filter(|again| SealedFile::named_by(again).is_none())
                    .zip(file.landed())
                    .map(|(again, landed)| (key_of(again), landed.clone()));
                let seen = self.enlarged.as_ref();
                if let (Some(landed), Some(Enlarged::Gallery(gallery))) = (file.landed(), seen) {
                    let staged = attachments::on_its_way(&target.key(), file);
                    gallery.update(cx, |gallery, cx| {
                        gallery::landed(gallery, &staged, landed, cx)
                    });
                }
                None
            }
            None => landed.ok(),
        };
        drop(draft);
        if let Some((landed, shown)) = put_here {
            (self.files_held()).update(cx, |files, cx| files.put_here(landed, shown, cx));
        }
        if let Some((again, landed)) = read_already {
            (self.files_held()).update(cx, |files, cx| files.reads_as(&again, landed, cx));
        }
        match left.map(|snapshot| (standing, snapshot)) {
            Some((Standing::Filed(path, _), snapshot)) => {
                self.remove_filed(vec![(path, snapshot)], cx);
            }
            Some((Standing::Kept(kept_as, file), _)) => {
                let kept_as = Some(kept_as);
                self.let_go_of_kept(vec![KeptFile { file, kept_as }], cx);
            }
            None => {}
        }
        self.advance(target, cx);
    }

    /// Lets go of files no message goes with, each by the name `Op::KeepFile` kept it under.
    pub(crate) fn let_go_of_kept(&mut self, files: Vec<KeptFile>, cx: &mut Context<Self>) {
        let mut by_name: BTreeMap<String, Vec<[u8; 32]>> = BTreeMap::new();
        for KeptFile { file, kept_as } in files {
            if let Some(kept_as) = kept_as {
                by_name.entry(kept_as).or_default().extend(file.chunks);
            }
        }
        for (kept_as, chunks) in by_name {
            let op = conversations_contract::Op::DropFile { kept_as, chunks };
            let ask = cx
                .host()
                .ask::<Submit<conversations_contract::Contract>>(op);
            cx.land(ask, |chat, answer, cx| {
                if let Some(said) = design::failure(&answer) {
                    chat.notice = said;
                    cx.notify();
                }
            })
            .detach();
        }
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
        let Some(mut draft) = self.drafts.get_mut(&key) else {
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
        let is_there_twice = (draft.attachments.iter())
            .any(|file| file.kept().is_some() && file.kept() == gone.kept());
        drop(draft);
        self.uploads.remove(&(key, id));
        release(gone.file.take(), cx);
        if let Some(file) = gone.landed() {
            if self.files().listened(file).is_some() {
                self.files_mut().silence();
            }
            match gone.kept() {
                Some(kept) if !is_there_twice => self.let_go_of_kept(vec![kept.clone()], cx),
                Some(_) => {}
                None => self.remove_filed(vec![(file.path.clone(), file.snapshot)], cx),
            }
        }
        self.advance(target, cx);
    }

    pub(crate) fn kept_files(&self, pane: Pane, seq: u64) -> Vec<Attachment> {
        let messages = self.messages(pane);
        let Some(message) = messages.iter().find(|message| message.seq == seq) else {
            return Vec::new();
        };
        files_of(&message.blocks)
    }

    /// What `known` says of the file a post still on its way from here shows as `file`.
    pub(crate) fn sent_from_here<T>(
        &self,
        file: &Attachment,
        known: impl Fn(&Attaching) -> Option<T>,
    ) -> Option<T> {
        self.drafts.values().find_map(|draft| {
            draft.waiting.iter().find_map(|post| {
                let key = post.target.key();
                let mut files = post.files.iter();
                let its = files.find(|its| attachments::stands_as(&key, its) == *file)?;
                known(its)
            })
        })
    }

    pub(crate) fn photo_sent_as(&self, file: &Attachment) -> Option<Arc<Image>> {
        let on_its_way = self.sent_from_here(file, |its| its.photo.clone());
        on_its_way.or_else(|| self.files().photos_landed.get(&key_of(file)).cloned())
    }

    pub(crate) fn drawing(&self, file: &Attachment) -> Option<Drawing> {
        let kept = self.files().picture(file);
        if let Some(Picture { blobs, size }) = kept {
            let from = DrawnFrom::File(blobs, self.photo_sent_as(file));
            return Some(Drawing { from, size });
        }
        let photo = self.sent_from_here(file, |its| its.photo.clone())?;
        let size = picture_size(photo.bytes())?;
        let from = DrawnFrom::Photo(photo);
        Some(Drawing { from, size })
    }

    pub(crate) fn message_id_at(&self, pane: Pane, seq: u64) -> Option<String> {
        let messages = self.messages(pane);
        let message = messages.iter().find(|message| message.seq == seq)?;
        Some(message.id.clone())
    }

    pub(crate) fn settle_files(&mut self, cx: &mut Context<Self>) {
        let Some(shows) = self.files().shows else {
            return;
        };
        let rows = self.room.as_ref().map(|room| room.held());
        let posted = (rows.iter())
            .flat_map(|rows| rows.rows())
            .filter(|row| !row.deleted)
            .map(|row| self.blocks_of(row))
            .chain(self.hosted.rows.iter().map(|row| &row.blocks))
            .flat_map(|blocks| conversations_contract::every_block(blocks))
            .filter_map(|block| match block {
                Block::Attachment(file) => Some(file),
                _ => None,
            })
            .filter(|file| !attachments::is_on_its_way(file));
        let mut drafted: Vec<Attachment> = Vec::new();
        for draft in self.drafts.values().filter(|_| self.room.is_some()) {
            let shown = (draft.attachments.iter())
                .filter(|file| file.is_picture(shows) || file.voice.is_some());
            drafted.extend(shown.filter_map(Attaching::read_as).cloned());
        }
        let offered = (self.picking.iter())
            .flat_map(|picking| picking.contents())
            .map(|kept| &kept.file);
        let wanted: Vec<&Attachment> = posted.chain(&drafted).chain(offered).collect();
        let opens = |file: &Attachment| self.sealed_file(&SealedFile::named_by(file)?);
        (self.files_held()).update(cx, |files, cx| files.hold(&wanted, opens, cx));
    }

    /// The file of a sealed message, by its [`SealedFile::id`], as a message opened here or a draft of
    /// this reader's has it.
    fn sealed_file(&self, id: &[u8; 32]) -> Option<SealedFile> {
        let drafted = || {
            self.drafts.values().find_map(|draft| {
                let waiting = draft.waiting.iter().flat_map(|post| &post.files);
                let mut sealed =
                    (draft.attachments.iter().chain(waiting)).filter_map(Attaching::sealed);
                sealed.find(|file| file.id() == *id).cloned()
            })
        };
        self.opened.file(id).cloned().or_else(drafted)
    }

    pub(crate) fn leave_gallery_video(&self) {
        if self.files().watches_in_the_gallery() {
            self.files_mut().watching = None;
        }
    }

    pub(crate) fn enlarge(&mut self, enlarged: Option<Enlarged>) {
        self.leave_gallery_video();
        self.enlarged = enlarged;
    }

    /// Asks the host where to save `file`, once until it answers: `control` answers once it is saved,
    /// and a refusal stands where the person is looking, in the gallery or over the messages.
    pub(crate) fn save_file(
        &mut self,
        file: &Attachment,
        control: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let Some(blobs) = self.files().chunks(file) else {
            return;
        };
        let (key, control) = (key_of(file), control.into());
        if !self.downloading.insert(key.clone()) {
            return;
        }
        self.unsaved_in_the_gallery(None, cx);
        let saved = cx.host().ask::<FileSave>(SaveFile {
            name: file.name.clone(),
            blobs,
        });
        let landed = cx.land(saved, move |chat, saved, cx| {
            chat.downloading.remove(&key);
            let opened = (chat.opening.as_ref()).is_some_and(|opening| opening.key == key);
            if opened {
                chat.opening = None;
            }
            match saved {
                Ok(true) => chat.answers.give(control, cx),
                Ok(false) => {}
                Err(refusal) => {
                    let why = design::sentence(&refusal);
                    if !chat.unsaved_in_the_gallery(Some((key, why.clone())), cx) {
                        chat.notice = why;
                    }
                }
            }
            cx.notify();
        });
        landed.detach();
        cx.notify();
    }

    pub(crate) fn is_downloading(&self, file: &Attachment) -> bool {
        self.downloading.contains(&key_of(file))
    }

    fn unsaved_in_the_gallery(
        &self,
        unsaved: Option<(FileKey, String)>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(Enlarged::Gallery(gallery)) = &self.enlarged else {
            return false;
        };
        gallery.update(cx, |gallery, cx| {
            gallery.pages.unsaved = unsaved;
            cx.notify();
        });
        true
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

    pub(crate) fn enlarge_face(&mut self, account: u64, name: String, cx: &mut Context<Self>) {
        self.close_menu();
        self.enlarge(Some(Enlarged::Face { account, name }));
        cx.notify();
    }

    pub(crate) fn open_in_files(&mut self, file: &Attachment, cx: &mut Context<Self>) {
        self.enlarge(None);
        match crate::links::file_link(&self.session.chain_id, file) {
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

/// A chunk blob for each segment of the held file, sealed by the host under `key`.
fn sealed_chunks(file: u64, size: u64, key: [u8; 32]) -> Vec<NewBlob> {
    (0..segments::count(size))
        .map(|index| NewBlob {
            kind: files_contract::CHUNK.into(),
            body: BlobBody::Sealed { file, index, key },
        })
        .collect()
}

/// Puts a held file sealed under a key drawn for it alone, and answers the key and its chunks.
async fn goes_up_sealed(
    host: &Host,
    file: u64,
    size: u64,
    mut sent: impl FnMut(u64),
) -> Result<([u8; 32], Vec<[u8; 32]>), Error> {
    let drawn = host.ask::<HostRandom>(seal::KEY as u32).await?;
    let key = (drawn.try_into())
        .map_err(|_| view::host::malformed(as_is!("the host drew no key").to_owned()))?;
    let blobs = sealed_chunks(file, size, key);
    if blobs.is_empty() {
        return Ok((key, Vec::new()));
    }
    let mut putting = host.subscribe::<OpPut>(PutBlobs { blobs });
    while let Some(item) = putting.next().await {
        match item? {
            Putting::Sent(bytes) => sent(bytes),
            Putting::Held(chunks) => return Ok((key, chunks)),
        }
    }
    Err(Error::new(
        view::methods::refusal::REQUEST_CLOSED,
        words::PUT_CLOSED,
    ))
}

fn unsealing(file: &SealedFile) -> Unseal {
    Unseal {
        key: file.key,
        blobs: file.chunks.clone(),
    }
}

/// A sealed message's file, which the host opens from here on. Its author said its size, so one its
/// chunks do not make up is no file.
async fn unsealed(
    host: &Host,
    file: &Attachment,
    sealed: SealedFile,
) -> Result<Option<Located>, Error> {
    if segments::count(file.size) != sealed.chunks.len() as u64 {
        return Ok(None);
    }
    host.ask::<BlobUnseal>(unsealing(&sealed)).await?;
    Ok(Some(Located {
        file: None,
        size: file.size,
        blobs: sealed.chunks.iter().copied().map(BlobId::Sha256).collect(),
        voice: Voice::in_meta(&sealed.meta),
        locked: Locked::ByItsMessage(sealed),
    }))
}

async fn locate(
    standing: Host,
    once: Host,
    file: Attachment,
    sealed: Option<SealedFile>,
) -> Result<Option<Located>, Error> {
    if SealedFile::named_by(&file).is_some() {
        return match sealed {
            Some(sealed) => unsealed(&once, &file, sealed).await,
            None => Ok(None),
        };
    }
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
    let locked = match held.meta.contains_key(files_contract::sealed::WRAP) {
        true => Locked::ByItsFolder,
        false => Locked::No,
    };
    let keep = reusable && locked == Locked::No;
    if keep {
        view::store::set(&once, &key, Some(&id));
    }
    Ok(Some(Located {
        file: Some(id),
        size: held.size,
        blobs: file_reads::blobs(&held),
        voice: Voice::in_meta(&held.meta),
        locked,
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
        locked,
    } = located;
    let preview = of_type(&file.content_type, &file.name, shows);
    let picture = match preview {
        Preview::Picture => view::pictures::picture_in_chunks(&host, &blobs, shows).await?,
        _ => None,
    };
    let text = match (shows_its_text(preview), blobs.first()) {
        (true, Some(first)) => crate::snippets::text(&blob(&host, first).await?),
        _ => None,
    };
    let site = match id.filter(|_| is_zipped(&file.name)) {
        Some(id) => holds_a_site(&host, &id, size).await.unwrap_or(false),
        None => false,
    };
    Ok(Shown {
        chunks: Some(chunks(&blobs)),
        picture,
        site,
        text,
        voice,
        locked,
    })
}

/// What a read of a file this device put up would find, where the put itself tells all of it: a
/// text's first lines, the site in a zip and a picture whose photo is not here are read.
fn put_from_here(file: &Attaching, standing: &Standing, shows: Shows) -> Option<Shown> {
    let (blobs, meta, locked) = match standing {
        Standing::Filed(_, put) => (put.chunks.clone(), &put.meta, Locked::No),
        Standing::Kept(_, sealed) => {
            let blobs = sealed.chunks.iter().copied().map(BlobId::Sha256).collect();
            (blobs, &sealed.meta, Locked::ByItsMessage(sealed.clone()))
        }
    };
    let preview = of_type(&file.content_type, &file.name, shows);
    let picture = match preview {
        Preview::Picture => {
            let photo = file.photo.as_ref()?.bytes();
            drawn_format(photo, shows)?;
            Some(Picture {
                blobs: blobs.iter().map(blob_get_id).collect(),
                size: picture_size(photo)?,
            })
        }
        _ => None,
    };
    let is_still_read = shows_its_text(preview) || is_zipped(&file.name);
    (!is_still_read).then(|| Shown {
        chunks: Some(chunks(&blobs)),
        picture,
        voice: Voice::in_meta(meta),
        locked,
        ..Shown::default()
    })
}

fn shows_its_text(preview: Preview) -> bool {
    matches!(preview, Preview::Text | Preview::Spec | Preview::Schema)
}

fn is_zipped(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".zip")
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
