//! Pictures a person puts in a page: picked, pasted, or let go over it. A file is first seen to be a
//! picture the page draws, and gets its place there, an image block with no address yet; then it goes
//! up to files, and the block takes the address it stands at. The page alone holds the place: whoever
//! moves it moves it, and whoever deletes it ends what goes up to it, so a picture taken out before it
//! is in files never comes to be there, nor does one whose place pages did not take.
use std::collections::BTreeMap;
use std::sync::Arc;

use file_reads::picked;
use files_contract::{BlobId, Change, Content};
use pages_contract::{BlockId, PageId};
use view::design::{Moves, Sent};
use view::file_preview::{Shows, drawn_format};
use view::picture::picture_size;
use view::prelude::*;

use crate::block::{Kind, Shape};
use crate::doc::Doc;
use crate::find::Place;
use crate::focus::Focus;
use crate::page_lines::Line;
use crate::unsent::Key;
use crate::{Pages, blocks, store, words};

/// Where in the page pictures are put.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum To {
    /// At the line the writer asked from, who goes on writing under them.
    Caret(BlockId),
    /// At a block they were let go over, wherever the writer is.
    Under(BlockId),
    /// In the place of a picture that has none.
    Place(BlockId),
}

impl To {
    fn block(self) -> BlockId {
        match self {
            To::Caret(block) | To::Under(block) | To::Place(block) => block,
        }
    }
}

/// A file the host holds for this view until this is let go of.
pub(crate) struct Held {
    host: Host,
    picked: Picked,
}

impl Held {
    pub(crate) fn each(host: &Host, files: Vec<Picked>) -> Vec<Held> {
        let held = |picked| Held {
            host: host.clone(),
            picked,
        };
        files.into_iter().map(held).collect()
    }

    pub(crate) fn name(&self) -> &str {
        &self.picked.name
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.host.notify::<FileRelease>(vec![self.picked.file]);
    }
}

/// A file seen to be a picture the page draws.
struct Photo {
    file: Held,
    format: ImageFormat,
    size: (u32, u32),
    shown: Option<Arc<Image>>,
}

/// What the files a person gave turned out to be.
#[derive(Default)]
pub(crate) struct Seen {
    photos: Vec<Photo>,
    others: Vec<String>,
    refused: Option<String>,
    /// Why the page takes none of the photos.
    untaken: Option<String>,
}

impl Seen {
    pub(crate) fn is_no_picture(&self) -> bool {
        self.photos.is_empty() & self.refused.is_none()
    }

    fn left_out(&self) -> Option<String> {
        let others = (!self.others.is_empty()).then(|| words::not_pictures(&self.others));
        self.refused.clone().or(others)
    }
}

async fn photo_of(host: &Host, file: Held) -> Result<Option<Photo>, Error> {
    let (handle, size) = (file.picked.file, file.picked.size);
    let read = |len: u64| {
        host.ask::<FileRead>(ReadFile {
            file: handle,
            offset: 0,
            len,
        })
    };
    let first = read(size.min(files_contract::CHUNK_SIZE)).await?;
    let drawn = drawn_format(&first, Shows::default()).zip(picture_size(&first));
    let Some((format, drawn_at)) = drawn else {
        return Ok(None);
    };
    let whole = match first.len() as u64 == size {
        true => Some(first),
        false => read(size).await.ok(),
    };
    Ok(Some(Photo {
        file,
        format,
        size: drawn_at,
        shown: whole.map(|bytes| Arc::new(Image::from_bytes(format, bytes))),
    }))
}

/// Sees which of `files` are pictures, and whether `page` may take one.
pub(crate) async fn look_at(host: Host, page: PageId, files: Vec<Held>) -> Seen {
    let mut seen = Seen::default();
    for file in files {
        let name = file.name().to_owned();
        match photo_of(&host, file).await {
            Ok(Some(photo)) => seen.photos.push(photo),
            Ok(None) => seen.others.push(name),
            Err(refusal) => seen.refused = Some(design::sentence(&refusal)),
        }
    }
    if !seen.photos.is_empty() {
        seen.untaken = store::takes_pictures(&host, page).await.err();
    }
    seen
}

/// How far a picture is on its way to its place.
enum Stage {
    /// Its bytes go to the network: how many have, of all the host sends for it.
    Putting {
        sent: u64,
        _file: Held,
        _put: Task<()>,
    },
    /// The network has its bytes, and pages is yet to say that the page has its place.
    Put { chunks: Vec<[u8; 32]> },
    /// files is asked for its path: past here nothing calls it back.
    Filing,
    /// Its place has `url` for its address. It shows as the writer gave it until it is read from files.
    Up { url: String },
    /// It did not go up, and why.
    Stopped(String),
}

pub(crate) struct Upload {
    pub(crate) name: String,
    pub(crate) size: (u32, u32),
    pub(crate) shown: Option<Arc<Image>>,
    original: String,
    content_type: &'static str,
    bytes: u64,
    stage: Stage,
}

impl Upload {
    /// How much of it is up, for one that has not stopped.
    pub(crate) fn went(&self) -> Option<Sent> {
        match &self.stage {
            Stage::Putting { sent, .. } => {
                let all = picked::framed(self.bytes).max(1);
                Some(Sent::Share(*sent as f32 / all as f32))
            }
            Stage::Put { .. } | Stage::Filing => Some(Sent::Gone),
            Stage::Up { .. } => Some(Sent::Whole),
            Stage::Stopped(_) => None,
        }
    }

    pub(crate) fn stopped(&self) -> Option<&str> {
        match &self.stage {
            Stage::Stopped(why) => Some(why),
            _ => None,
        }
    }

    fn is_going(&self) -> bool {
        self.waits_for_its_place() | matches!(self.stage, Stage::Filing)
    }

    /// Whether files is yet to be asked for its path, which it is once pages holds its place.
    fn waits_for_its_place(&self) -> bool {
        matches!(self.stage, Stage::Putting { .. } | Stage::Put { .. })
    }

    /// Whether it still has to do with its place, which holds a block of `kind` now.
    fn belongs_in(&self, kind: Option<&Kind>) -> bool {
        match &self.stage {
            Stage::Putting { .. } | Stage::Put { .. } | Stage::Stopped(_) => {
                kind.is_some_and(|kind| kind.awaits_its_picture())
            }
            Stage::Filing => true,
            Stage::Up { url } => matches!(kind, Some(Kind::Image { url: at }) if at == url),
        }
    }

    fn put(&self, path: String, page: PageId, chunks: Vec<[u8; 32]>, by: Option<u64>) -> Change {
        let said = [
            ("source.program", pages_contract::PROGRAM.to_owned()),
            ("source.page", page.to_string()),
            ("name", self.original.clone()),
            ("content-type", self.content_type.to_owned()),
        ];
        let uploader = by.map(|by| ("uploader", by.to_string()));
        let meta = said.into_iter().chain(uploader);
        Change::Put {
            path,
            exec: false,
            meta: meta.map(|(key, said)| (key.to_owned(), said)).collect(),
            content: Content::Chunks {
                size: self.bytes,
                chunks: chunks.into_iter().map(BlobId::Sha256).collect(),
            },
        }
    }
}

type At = (Key, BlockId);

/// The pictures on their way to their places, on the page open and on those left since.
#[derive(Default)]
pub(crate) struct Uploads {
    at: BTreeMap<At, Upload>,
    moves: Moves<BlockId, Sent>,
}

impl Uploads {
    pub(crate) fn go_to(&self, page: Key) -> bool {
        let mut there = self.at.iter().filter(|((key, _), _)| *key == page);
        there.any(|(_, upload)| upload.is_going())
    }

    pub(crate) fn of(&self, page: Key) -> impl Iterator<Item = (BlockId, &Upload)> {
        (self.at.iter())
            .filter(move |((key, _), _)| *key == page)
            .map(|((_, block), upload)| (*block, upload))
    }

    /// The page left the screen, and with it what only a screen shows of them.
    pub(crate) fn left(&mut self, page: Key) {
        self.at
            .retain(|(key, _), upload| (*key != page) | upload.is_going());
    }

    pub(crate) fn before(&self, block: BlockId, went: Sent, cx: &App) -> Option<Sent> {
        Some(self.moves.row(block, went, cx)?.from)
    }
}

impl Pages {
    pub(crate) fn upload_to(&self, block: BlockId) -> Option<&Upload> {
        self.uploads.at.get(&(self.open_key()?, block))
    }

    /// Why the page open takes no picture of this account's, where that is known.
    fn takes_none(&self) -> Option<&'static str> {
        let is_anothers = self.doc.as_ref().is_some_and(Doc::is_anothers);
        match is_anothers {
            true => Some(words::NOT_YOUR_PAGE.said()),
            false => (self.is_kept_from_others()).then_some(words::NO_PICTURE_HERE.said()),
        }
    }

    /// Asks for the pictures to put there. A browser opens its picker inside a press alone, so nothing
    /// is waited for before it.
    pub(crate) fn picks_pictures(&mut self, to: To, cx: &mut Context<Self>) {
        cx.notify();
        let Some(key) = self.open_key() else { return };
        if let Some(why) = self.takes_none() {
            return self.says_of_the_page(why.to_owned());
        }
        let multiple = !matches!(to, To::Place(_));
        let ask = cx.host().ask::<FilePick>(Pick { multiple });
        cx.land(ask, move |view, picked, cx| match picked {
            Ok(files) => view.takes_files(key, to, files, cx),
            Err(refusal) => {
                view.note = Some(design::sentence(&refusal));
                cx.notify();
            }
        })
        .detach();
    }

    pub(crate) fn takes_dropped(&mut self, over: Line, files: &[Picked], cx: &mut Context<Self>) {
        let end = || self.doc.as_ref()?.rows.last().map(|row| row.id);
        let block = match over {
            Line::Block(id) | Line::Table(id, _) => Some(id),
            Line::End => end(),
        };
        if let Some((key, block)) = self.open_key().zip(block) {
            self.takes_files(key, To::Under(block), files.to_vec(), cx);
        }
    }

    fn takes_files(&mut self, key: Key, to: To, files: Vec<Picked>, cx: &mut Context<Self>) {
        let files = Held::each(&cx.host(), files);
        if files.is_empty() {
            return;
        }
        let looked = look_at(cx.host(), key.1, files);
        cx.hear(looked, move |view, seen, cx| view.puts(key, to, seen, cx))
            .detach();
    }

    pub(crate) fn puts(&mut self, key: Key, to: To, seen: Seen, cx: &mut Context<Self>) {
        cx.notify();
        self.note = seen.left_out().or(self.note.take());
        let photos = seen.photos;
        let names: Vec<String> = photos.iter().map(|photo| named(&photo.file)).collect();
        if names.is_empty() {
            return;
        }
        let is_anothers = self.held(key).is_some_and(|doc| doc.is_anothers());
        let not_theirs = is_anothers.then(|| words::NOT_YOUR_PAGE.to_owned());
        if let Some(why) = seen.untaken.or(not_theirs) {
            return match self.is_open(key) {
                true => self.says_of_the_page(why),
                false => self.tells(key, words::left_before(&names)),
            };
        }
        let writes_in = self.open_page.focus.row().filter(|_| self.is_open(key));
        let Some(doc) = self.held(key) else {
            return self.tells(key, words::left_before(&names));
        };
        let asked = to.block();
        let is_there = doc.row(asked).is_some();
        let at = match is_there {
            true => Some(asked),
            false => doc.rows.last().map(|row| row.id),
        };
        let Some(at) = at else { return };
        let is_a_place = matches!(to, To::Place(_)) & doc.awaits_a_picture(at);
        let goes_on = match to {
            To::Caret(_) => is_there,
            To::Under(_) | To::Place(_) => (writes_in == Some(at)) & doc.gives_its_place(at),
        };
        let (places, below) = match is_a_place {
            true => (vec![at], None),
            false => doc.sets_down_places(at, &names, goes_on),
        };
        if let Some(below) = below.filter(|_| writes_in == Some(at)) {
            self.open_page.focus = Focus::on(Some(below));
            self.open_page.pending_focus = Some(Place::Block(below));
        }
        for (block, photo) in places.into_iter().zip(photos) {
            self.goes_up((key, block), photo, cx);
        }
        self.edited_on(key, cx);
    }

    fn goes_up(&mut self, at: At, photo: Photo, cx: &mut Context<Self>) {
        let name = named(&photo.file);
        let original = photo.file.picked.name.clone();
        let (file, bytes) = (photo.file.picked.file, photo.file.picked.size);
        let blobs = picked::chunks(file, bytes);
        let put = cx.follow_then::<OpPut>(
            PutBlobs { blobs },
            move |view, item, cx| match item {
                Ok(Putting::Sent(now)) => view.sent(at, now, cx),
                Ok(Putting::Held(chunks)) => view.put(at, chunks, cx),
                Err(refusal) => view.stops(at, &design::sentence(&refusal), cx),
            },
            move |view, _, cx| {
                let upload = view.uploads.at.get(&at);
                let is_cut_off = upload.is_some_and(|upload| match upload.stage {
                    Stage::Putting { .. } => true,
                    Stage::Put { .. } | Stage::Filing | Stage::Up { .. } | Stage::Stopped(_) => {
                        false
                    }
                });
                if is_cut_off {
                    view.stops(at, &words::PUT_CLOSED, cx);
                }
            },
        );
        let stage = Stage::Putting {
            sent: 0,
            _file: photo.file,
            _put: put,
        };
        let upload = Upload {
            name,
            size: photo.size,
            shown: photo.shown,
            original,
            content_type: photo.format.mime_type(),
            bytes,
            stage,
        };
        self.uploads.at.insert(at, upload);
    }

    fn sent(&mut self, at: At, now: u64, cx: &mut Context<Self>) {
        let upload = self.uploads.at.get_mut(&at);
        if let Some(Stage::Putting { sent, .. }) = upload.map(|upload| &mut upload.stage) {
            *sent = now;
            cx.notify();
        }
    }

    fn put(&mut self, at: At, chunks: Vec<[u8; 32]>, cx: &mut Context<Self>) {
        if let Some(upload) = self.uploads.at.get_mut(&at) {
            upload.stage = Stage::Put { chunks };
            cx.notify();
        }
    }

    fn awaits(&mut self, (key, block): At) -> bool {
        let doc = self.held(key);
        doc.is_some_and(|doc| doc.awaits_a_picture(block))
    }

    fn files(&mut self, at: At, cx: &mut Context<Self>) {
        let stage = self.uploads.at.get(&at).map(|upload| &upload.stage);
        let Some(Stage::Put { chunks }) = stage else {
            return;
        };
        let chunks = chunks.clone();
        cx.notify();
        let (key, _) = at;
        let goes_there = self.awaits(at) & (key.0 == self.me);
        let doc = self.held(key).filter(|_| goes_there);
        let Some(folder) = doc.map(|doc| blocks::mint(&mut doc.next)) else {
            self.uploads.at.remove(&at);
            return self.drop_saved(cx);
        };
        let Some(upload) = self.uploads.at.get_mut(&at) else {
            return;
        };
        let (root, page) = (pages_contract::FILES_ROOT, key.1);
        let path = format!("/{root}/{page}/{folder}/{}", upload.name);
        let change = upload.put(path.clone(), page, chunks, key.0);
        let message = words::put_in_a_page(&upload.name);
        upload.stage = Stage::Filing;
        let filed = store::file_picture(cx.host().unfelt(), page, message, change);
        cx.hear(filed, move |view, filed, cx| {
            view.filed(at, path, filed, cx)
        })
        .detach();
    }

    fn filed(
        &mut self,
        at: At,
        path: String,
        filed: Result<Option<BlobId>, String>,
        cx: &mut Context<Self>,
    ) {
        match (filed, self.awaits(at)) {
            (Ok(_), true) => self.fills(at, &path, cx),
            (Ok(base), false) => {
                self.uploads.at.remove(&at);
                self.takes_out(path, base, cx);
                self.drop_saved(cx);
            }
            (Err(why), _) => self.stops(at, &why, cx),
        }
    }

    fn fills(&mut self, at: At, path: &str, cx: &mut Context<Self>) {
        let (key, block) = at;
        let Some(upload) = self.uploads.at.get_mut(&at) else {
            return;
        };
        upload.stage = Stage::Up {
            url: path.to_owned(),
        };
        let name = upload.name.clone();
        if let Some(doc) = self.held(key) {
            doc.fills(block, &name, path);
        }
        if !self.is_open(key) {
            self.uploads.at.remove(&at);
        }
        self.edited_on(key, cx);
    }

    /// Takes a picture out of files again whose place went while files was asked for its path.
    fn takes_out(&mut self, path: String, base: Option<BlobId>, cx: &mut Context<Self>) {
        let Some(base) = base else { return };
        let name = path.rsplit('/').next().unwrap_or_default();
        let message = words::out_of_a_page(name);
        let taken = store::take_out(cx.host().unfelt(), base, message, path);
        cx.hear(taken, |view, taken, cx| {
            if let Err(why) = taken {
                view.note = Some(why);
                cx.notify();
            }
        })
        .detach();
    }

    fn stops(&mut self, at: At, why: &str, cx: &mut Context<Self>) {
        let (key, _) = at;
        let Some(upload) = self.uploads.at.get_mut(&at) else {
            return;
        };
        let name = upload.name.clone();
        upload.stage = Stage::Stopped(words::did_not_go_up(&name, why));
        if !self.is_open(key) {
            if let Some(title) = self.left.get(&key).map(Doc::called) {
                self.tells(key, words::did_not_go_up_to(&title, &name, why));
            }
            self.uploads.at.remove(&at);
            self.drop_saved(cx);
        }
        cx.haptic(Haptic::Failed);
        cx.notify();
    }

    /// Says over whatever is open what became of a picture for a page left since, to its writer alone.
    fn tells(&mut self, page: Key, said: String) {
        if page.0 == self.me {
            self.note = Some(said);
        }
    }

    /// Takes each picture as far as its place lets it: one whose place went, or was given another, is
    /// let go of, so none goes up for nobody; files is asked for one once pages holds its place; and
    /// one whose place pages did not take stops.
    pub(crate) fn settle_uploads(&mut self, cx: &mut Context<Self>) {
        let (open, left) = (&self.doc, &self.left);
        let before = self.uploads.at.len();
        self.uploads.at.retain(|(key, block), upload| {
            let open = open.as_ref().filter(|doc| doc.key() == *key);
            let row = open
                .or_else(|| left.get(key))
                .and_then(|doc| doc.row(*block));
            upload.belongs_in(row.map(|row| &row.block.kind))
        });
        if self.uploads.at.len() < before {
            self.drop_saved(cx);
        }
        let waiting = (self.uploads.at.iter()).filter(|(_, upload)| upload.waits_for_its_place());
        let waiting: Vec<At> = waiting.map(|(at, _)| *at).collect();
        for at in waiting {
            let (key, block) = at;
            let stands = self.held(key).and_then(|doc| doc.has_taken_a_place(block));
            match stands {
                Some(Ok(())) => self.files(at, cx),
                Some(Err(why)) => self.stops(at, &why, cx),
                None => {}
            }
        }
    }
}

fn named(file: &Held) -> String {
    picked::named(file.name(), &[])
}
