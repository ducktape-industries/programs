//! What an agent sees: each image a message carries, `image_view` opens or a workspace answers, kept
//! as its source (a files snapshot or a blob held for the conversation) by its frame. Each request names
//! a picture by the blobs that hold its bytes, which the model node reads: the file's own chunks, or a
//! scaled copy's blob. Which of them is settled once: at once for a plain JPEG a call answered with its
//! sides and chunks, else by a member that looks at it through `$reads`. One the model can't take is words.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;

use ::image::{DynamicImage, ImageFormat, Rgb, RgbImage, codecs::jpeg::JpegEncoder};
use ::program::{BlobId, Ctx, Error, ExecCtx, HashKind, QueryCtx, Range, all, code};
use abi::role::reads;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use files_trait::{EntryInfo, Node};
pub(crate) use model_wire::picture::{Format, dimensions, format, plain_jpeg};

use crate::calls::refusal;
use crate::state::{
    CALL_PICTURES, HELD_PICTURES, HIDDEN, LOOKING, PICTURE_WORDS, PICTURES, PICTURES_SHOWN,
    RUNNING, THREADS,
};
use crate::tools::files::{chunks, hold_chunks, read_here, resolved, stat};
use crate::turns::held_on;
use crate::{Frame, PART, ThreadRow, Wire};

// The least that any provider asked so far takes of one image, so that a conversation can move between them.
const MOST_BASE64: u64 = 5 * 1024 * 1024;
const LONGEST_SIDE: u32 = 8000;
pub(crate) const LONGEST_SIDE_LOOKED_AT: u32 = 1568;

fn fits_a_request(size: u64) -> Result<(), String> {
    match size.div_ceil(3).saturating_mul(4) <= MOST_BASE64 {
        true => Ok(()),
        false => Err("too large to show: an image may be at most 5 MB as base64".to_owned()),
    }
}

fn fits_a_side(width: u32, height: u32) -> Result<(), String> {
    match width.max(height) <= LONGEST_SIDE {
        true => Ok(()),
        false => Err(format!(
            "{width}×{height} px, too large to show: an image may be at most {LONGEST_SIDE} px on a side"
        )),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Picture {
    pub name: String,
    pub source: PictureSource,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum PictureSource {
    File {
        path: String,
        snapshot: BlobId,
    } = 0,
    Blob {
        blob: BlobId,
        len: u64,
    } = 1,
    Sealed {
        blob: BlobId,
        len: u64,
        agent: u64,
        node: Vec<u8>,
    } = 2,
    Voice {
        path: String,
        snapshot: BlobId,
        sound: Vec<BlobId>,
    } = 3,
    /// A file whose bytes are a plain JPEG (model-wire's `plain_jpeg`), as whoever read them for the call
    /// that answered it said, with what its request needs of it.
    PlainJpeg {
        path: String,
        snapshot: BlobId,
        width: u32,
        height: u32,
        size: u64,
        chunks: Vec<BlobId>,
    } = 4,
}

impl Picture {
    pub(crate) fn label(&self) -> String {
        match &self.source {
            PictureSource::File { path, snapshot }
            | PictureSource::PlainJpeg { path, snapshot, .. }
            | PictureSource::Voice { path, snapshot, .. } => {
                named_with_what_opens_it(&self.name, path, snapshot)
            }
            PictureSource::Blob { blob, .. } => {
                format!(
                    "{} (screenshot blob {})",
                    self.name,
                    abi::hex(blob.digest())
                )
            }
            PictureSource::Sealed { blob, .. } => {
                format!("{} (sealed blob {})", self.name, abi::hex(blob.digest()))
            }
        }
    }
}

pub(crate) fn named_with_what_opens_it(name: &str, path: &str, snapshot: &BlobId) -> String {
    let at = abi::hex(snapshot.digest());
    format!("{name} (files {path} at snapshot {at})")
}

// the pictures up to frame `through` that the model refused a request over, in its words
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Hidden {
    pub through: u64,
    pub why: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ShownPicture {
    pub wire: Wire,
    pub index: u64,
    pub label: String,
    pub media: String,
    pub held: HeldPicture,
}

/// How the conversation holds a picture for its requests: the blobs of its bytes, `size` of them in
/// all, which a request names; or the base64 a request splices, as pictures were held before that.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum HeldPicture {
    Part(BlobId) = 0,
    Bytes { blobs: Vec<BlobId>, size: u64 } = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PictureWords {
    pub wire: Wire,
    pub index: u64,
    pub text: String,
}

pub(crate) enum Look {
    Image {
        label: String,
        media: String,
        part: BlobId,
    },
    Kept {
        label: String,
        media: String,
        blobs: Vec<BlobId>,
    },
    Sealed {
        label: String,
        blob: BlobId,
        agent: u64,
        node: Vec<u8>,
    },
    Words(String),
}

pub(crate) type Looks = BTreeMap<u64, Vec<Look>>;

pub(crate) type Tried = BTreeSet<(u64, u64)>;

pub(crate) struct Unshown {
    pub seq: u64,
    pub index: u64,
}

pub(crate) fn is_pdf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-")
}

pub(crate) fn keep(ctx: &ExecCtx, thread: u64, seq: u64, pictures: Vec<Picture>) {
    if !pictures.is_empty() {
        PICTURES.put(ctx, &(thread, seq), &pictures);
    }
}

pub(crate) fn hold(ctx: &ExecCtx, thread: u64, index: u64, pictures: Vec<Picture>) {
    if !pictures.is_empty() {
        HELD_PICTURES.put(ctx, &(thread, index), &pictures);
    }
}

pub(crate) fn unhold(ctx: &ExecCtx, thread: u64, index: u64, seq: u64) -> Result<(), Error> {
    if let Some(pictures) = HELD_PICTURES.get(ctx, &(thread, index))? {
        PICTURES.put(ctx, &(thread, seq), &pictures);
        HELD_PICTURES.remove(ctx, &(thread, index));
    }
    Ok(())
}

pub(crate) fn opened(ctx: &ExecCtx, thread: u64, call: &str, pictures: Vec<Picture>) {
    CALL_PICTURES.put(ctx, &(thread, call.to_owned()), &pictures);
}

pub(crate) fn added(ctx: &ExecCtx, thread: u64, call: &str, picture: Picture) -> Result<(), Error> {
    held_from(ctx, thread, std::slice::from_ref(&picture))?;
    let key = (thread, call.to_owned());
    let mut pictures = CALL_PICTURES.get(ctx, &key)?.unwrap_or_default();
    pictures.push(picture);
    CALL_PICTURES.put(ctx, &key, &pictures);
    Ok(())
}

pub(crate) fn taken(ctx: &ExecCtx, thread: u64, call: &str) -> Result<Vec<Picture>, Error> {
    let key = (thread, call.to_owned());
    let pictures = CALL_PICTURES.get(ctx, &key)?.unwrap_or_default();
    CALL_PICTURES.remove(ctx, &key);
    Ok(pictures)
}

pub(crate) fn dropped(ctx: &ExecCtx, thread: u64, call: &str) -> Result<(), Error> {
    let pictures = taken(ctx, thread, call)?;
    let_go_of_sources(ctx, thread, &pictures);
    Ok(())
}

pub(crate) fn forked(ctx: &ExecCtx, from: u64, to: u64, frames: &[Frame]) -> Result<(), Error> {
    for frame in frames {
        if let Some(pictures) = PICTURES.get(ctx, &(from, frame.seq))? {
            held_from(ctx, to, &pictures)?;
            PICTURES.put(ctx, &(to, frame.seq), &pictures);
        }
    }
    if let Some(hidden) = HIDDEN.get(ctx, &from)? {
        HIDDEN.put(ctx, &to, &hidden);
    }
    Ok(())
}

fn held_from(ctx: &ExecCtx, thread: u64, pictures: &[Picture]) -> Result<(), Error> {
    for picture in pictures {
        if let PictureSource::Sealed { blob, .. } = &picture.source {
            ctx.blob_hold_on(*blob, source_line(thread, blob))?;
        }
    }
    Ok(())
}

pub(crate) fn let_go_of_sources(ctx: &ExecCtx, thread: u64, pictures: &[Picture]) {
    for picture in pictures {
        if let PictureSource::Sealed { blob, .. } = &picture.source {
            ctx.blob_release_lines(source_line(thread, blob));
        }
    }
}

fn source_line(thread: u64, blob: &BlobId) -> Vec<u8> {
    let line = [b"picture-blob/".as_slice(), &abi::encode(blob)].concat();
    held_on(thread, &line)
}

pub(crate) fn hide(ctx: &ExecCtx, thread: u64, why: &str) -> Result<bool, Error> {
    let held = PICTURES.scan(ctx, PICTURES.prefix_of(&thread))?;
    let is_image = |picture: &Picture| !matches!(picture.source, PictureSource::Voice { .. });
    let newest = (held.into_iter())
        .filter(|(_, pictures)| pictures.iter().any(is_image))
        .map(|((_, seq), _)| seq)
        .filter(|seq| *seq < NOT_IN_A_FRAME)
        .max();
    let before = HIDDEN.get(ctx, &thread)?.map_or(0, |hidden| hidden.through);
    let Some(through) = newest.filter(|seq| *seq > before) else {
        return Ok(false);
    };
    let why = why.to_owned();
    HIDDEN.put(ctx, &thread, &Hidden { through, why });
    let_go_through(ctx, thread, through)?;
    Ok(true)
}

pub(crate) fn looks(
    ctx: &ExecCtx,
    thread: u64,
    wire: Wire,
    frames: &[Frame],
) -> Result<Looks, Error> {
    let hidden = HIDDEN.get(ctx, &thread)?;
    let mut looks = Looks::new();
    for frame in frames {
        if crate::turns::is_left_out(ctx, thread, frame.seq) {
            continue;
        }
        let refused = hidden.as_ref().filter(|hidden| frame.seq <= hidden.through);
        let shown = looks_at(ctx, thread, frame.seq, wire, refused)?;
        looks.extend(shown.map(|shown| (frame.seq, shown)));
    }
    Ok(looks)
}

fn looks_at(
    ctx: &ExecCtx,
    thread: u64,
    seq: u64,
    wire: Wire,
    refused: Option<&Hidden>,
) -> Result<Option<Vec<Look>>, Error> {
    let key = (thread, seq);
    let Some(pictures) = PICTURES.get(ctx, &key)? else {
        return Ok(None);
    };
    let (kept, other_wires): (Vec<ShownPicture>, Vec<ShownPicture>) = PICTURES_SHOWN
        .get(ctx, &key)?
        .unwrap_or_default()
        .into_iter()
        .partition(|shown| shown.wire == wire);
    for shown in &other_wires {
        ctx.blob_release_lines(shown_line(thread, seq, shown.index, shown.wire));
    }
    let mut looks = Vec::new();
    for (index, picture) in (0u64..).zip(&pictures) {
        let at = PictureAt {
            thread,
            seq,
            index,
            wire,
        };
        looks.push(kept_look(ctx, at, picture, refused, &kept)?);
    }
    let dropped_wires = !other_wires.is_empty();
    match (dropped_wires, kept.is_empty()) {
        (false, _) => {}
        (true, true) => PICTURES_SHOWN.remove(ctx, &key),
        (true, false) => PICTURES_SHOWN.put(ctx, &key, &kept),
    }
    Ok(Some(looks))
}

/// Where the pictures of a call stand while the turn that made it goes on and no frame holds them yet:
/// past every frame, by the call's place in the turn.
const NOT_IN_A_FRAME: u64 = 1 << 63;

/// What a turn that goes on is shown of the pictures one of its calls answered with.
pub(crate) async fn of_a_call(
    ctx: &Ctx,
    thread: u64,
    index: u64,
    call: &str,
    wire: Wire,
) -> Result<Vec<Look>, Error> {
    let pictures = CALL_PICTURES.get(ctx, &(thread, call.to_owned()))?;
    let Some(pictures) = pictures.filter(|pictures| !pictures.is_empty()) else {
        return Ok(Vec::new());
    };
    let seq = NOT_IN_A_FRAME + index;
    let of_files = (0u64..).zip(&pictures);
    let unshown = of_files
        .filter(|(_, picture)| is_of_a_file(picture))
        .map(|(index, _)| Unshown { seq, index })
        .collect();
    keep(ctx, thread, seq, pictures);
    show(ctx, thread, wire, unshown).await?;
    Ok(looks_at(ctx, thread, seq, wire, None)?.unwrap_or_default())
}

pub(crate) fn no_longer_of_a_call(ctx: &ExecCtx, thread: u64, index: u64) -> Result<(), Error> {
    let key = (thread, NOT_IN_A_FRAME + index);
    for shown in PICTURES_SHOWN.get(ctx, &key)?.unwrap_or_default() {
        ctx.blob_release_lines(shown_line(thread, key.1, shown.index, shown.wire));
    }
    PICTURES_SHOWN.remove(ctx, &key);
    PICTURE_WORDS.remove(ctx, &key);
    PICTURES.remove(ctx, &key);
    Ok(())
}

fn is_of_a_file(picture: &Picture) -> bool {
    matches!(
        picture.source,
        PictureSource::File { .. } | PictureSource::PlainJpeg { .. }
    )
}

// whether a read this conversation goes on from, of its pictures (`show`) or its files (`copies.rs`),
// is still out: one this code made; an older one a harness update cut off is let go
pub(crate) fn looking(ctx: &ExecCtx, thread: u64) -> Result<bool, Error> {
    let Some(made) = LOOKING.get(ctx, &thread)? else {
        return Ok(false);
    };
    let since = RUNNING.get(ctx)?.map_or(0, |(_, since)| since);
    let live = made >= since;
    if !live {
        LOOKING.remove(ctx, &thread);
    }
    Ok(live)
}

// the pictures of the frames a request reads afresh that are neither shown nor words on `wire` yet,
// but those this drive asked for already
pub(crate) fn unshown(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    wire: Wire,
    tried: &Tried,
) -> Result<Vec<Unshown>, Error> {
    let hidden = HIDDEN.get(ctx, &thread.id)?.map(|hidden| hidden.through);
    let whole = PICTURES.prefix_of(&thread.id);
    let range = Range::new(PICTURES.key(&(thread.id, thread.tail_from)), whole.end);
    let mut unshown = Vec::new();
    for ((_, seq), pictures) in PICTURES.scan(ctx, range)? {
        let refused = hidden.is_some_and(|through| seq <= through);
        if refused || crate::turns::is_left_out(ctx, thread.id, seq) {
            continue;
        }
        let key = (thread.id, seq);
        let shown = PICTURES_SHOWN.get(ctx, &key)?.unwrap_or_default();
        let words = PICTURE_WORDS.get(ctx, &key)?.unwrap_or_default();
        for (index, picture) in (0u64..).zip(&pictures) {
            if !is_of_a_file(picture) {
                continue;
            }
            let imaged = shown
                .iter()
                .any(|shown| shown.wire == wire && shown.index == index);
            let said = words
                .iter()
                .any(|kept| kept.wire == wire && kept.index == index);
            if !imaged && !said && !tried.contains(&(seq, index)) {
                unshown.push(Unshown { seq, index });
            }
        }
    }
    Ok(unshown)
}

// each picture kept as what shows it, the blobs every request names, else its words: a plain JPEG by what
// is known of it already, and any other as a member that looks at it finds
pub(crate) async fn show(
    ctx: &Ctx,
    thread: u64,
    wire: Wire,
    unshown: Vec<Unshown>,
) -> Result<(), Error> {
    let mut unread = Vec::new();
    for at in unshown {
        if !shown_unread(ctx, thread, wire, &at)? {
            unread.push(at);
        }
    }
    match unread.is_empty() {
        true => Ok(()),
        false => look_at(ctx, thread, wire, unread).await,
    }
}

fn pictured(ctx: &ExecCtx, thread: u64, at: &Unshown) -> Result<Option<Picture>, Error> {
    let pictures = PICTURES.get(ctx, &(thread, at.seq))?.unwrap_or_default();
    let index = usize::try_from(at.index).ok();
    Ok(index.and_then(|index| pictures.into_iter().nth(index)))
}

// whether a picture is settled without a member reading it
fn shown_unread(ctx: &ExecCtx, thread: u64, wire: Wire, at: &Unshown) -> Result<bool, Error> {
    let Some(picture) = pictured(ctx, thread, at)? else {
        return Ok(false);
    };
    let label = picture.label();
    let PictureSource::PlainJpeg {
        width,
        height,
        size,
        chunks,
        ..
    } = picture.source
    else {
        return Ok(false);
    };
    let side = (width, height);
    if !taken_whole(side, size) {
        return Ok(false);
    }
    let media = Format::Jpeg.media();
    let seen = Seen::File {
        label: format!("{label}: {}", described(media, size, side)),
        media: media.to_owned(),
        size,
        chunks,
    };
    keep_seen(ctx, thread, wire, at, seen)
}

// each picture looked at off the block path, `$reads` asking harness `Look`, and what it answers kept
async fn look_at(ctx: &Ctx, thread: u64, wire: Wire, unshown: Vec<Unshown>) -> Result<(), Error> {
    LOOKING.put(ctx, &thread, &ctx.env().height);
    let program = ctx.env().program.clone();
    let mut tickets = Vec::new();
    let mut calls = Vec::new();
    for at in &unshown {
        let query = crate::Query::Look {
            thread,
            seq: at.seq,
            index: at.index,
            wire,
        };
        let asked = reads::Op::Read {
            target: program.clone(),
            query: abi::encode(&query),
        };
        let mut call = ctx.call_raw(reads::PROGRAM, abi::encode(&asked));
        tickets.push(call.ticket());
        calls.push(call);
    }
    let answers = all(calls).await;
    LOOKING.remove(ctx, &thread);
    for ((at, ticket), answered) in unshown.iter().zip(tickets).zip(answers) {
        let read = answered.and_then(|bytes| {
            abi::decode::<reads::Read>(&bytes).map_err(::program::kernel::error_from)
        });
        let seen = match read {
            Ok(read) => held(ctx, &read),
            Err(error) if error.code == code::TRAP => unread(ctx, thread, at, &error)?,
            Err(_) => None,
        };
        if let Some(seen) = seen {
            keep_seen(ctx, thread, wire, at, seen)?;
        }
        if let Ok(ticket) = ticket {
            ctx.blob_release_lines(::program::kernel::read_line(ticket));
        }
    }
    Ok(())
}

// what a picture reads as from now on where its read trapped, as past the fuel one read may burn:
// another member would spend it again. Any other refusal tells of the member that answered, or that
// none did, never of the picture, so nothing is kept and the next request has it read again
fn unread(ctx: &ExecCtx, thread: u64, at: &Unshown, error: &Error) -> Result<Option<Seen>, Error> {
    Ok(pictured(ctx, thread, at)?.map(|picture| {
        Seen::Words(format!(
            "{}: not shown, as reading it was refused ({}); a copy with fewer pixels takes less to read",
            picture.label(),
            refusal(error)
        ))
    }))
}

fn held(ctx: &ExecCtx, read: &reads::Read) -> Option<Seen> {
    let held = ctx.blob_get(read.entry.id)?;
    abi::decode::<Seen>(&held.body).ok()
}

// whether the picture is settled: not where files let go of a chunk since it was read
fn keep_seen(
    ctx: &ExecCtx,
    thread: u64,
    wire: Wire,
    at: &Unshown,
    seen: Seen,
) -> Result<bool, Error> {
    let open = THREADS.get(ctx, &thread)?.is_some_and(|row| !row.closed);
    let hidden = HIDDEN
        .get(ctx, &thread)?
        .is_some_and(|hidden| at.seq <= hidden.through);
    if !open || hidden {
        return Ok(true);
    }
    let key = (thread, at.seq);
    let mut kept = PICTURES_SHOWN.get(ctx, &key)?.unwrap_or_default();
    let shown = kept
        .iter()
        .any(|shown| shown.wire == wire && shown.index == at.index);
    if shown {
        return Ok(true);
    }
    let line = shown_line(thread, at.seq, at.index, wire);
    let (label, media, held) = match seen {
        Seen::Words(text) => {
            keep_words(ctx, key, wire, at.index, text)?;
            return Ok(true);
        }
        Seen::File {
            label,
            media,
            size,
            chunks,
        } => match hold_chunks(ctx, &line, &chunks) {
            Ok(()) => {
                let blobs = chunks;
                (label, media, HeldPicture::Bytes { blobs, size })
            }
            Err(error) if error.code == code::NOT_FOUND => {
                ctx.blob_release_lines(line);
                return Ok(false);
            }
            Err(error) => return Err(error),
        },
        Seen::Copy {
            label,
            media,
            bytes,
        } => {
            let size = bytes.len() as u64;
            let blobs = vec![ctx.blob_put_on(HashKind::Sha256, PART, bytes, line)?];
            (label, media, HeldPicture::Bytes { blobs, size })
        }
    };
    kept.push(ShownPicture {
        wire,
        index: at.index,
        label,
        media,
        held,
    });
    PICTURES_SHOWN.put(ctx, &key, &kept);
    Ok(true)
}

fn keep_words(
    ctx: &ExecCtx,
    key: (u64, u64),
    wire: Wire,
    index: u64,
    text: String,
) -> Result<(), Error> {
    let mut words: Vec<PictureWords> = PICTURE_WORDS
        .get(ctx, &key)?
        .unwrap_or_default()
        .into_iter()
        .filter(|kept| kept.wire == wire && kept.index != index)
        .collect();
    words.push(PictureWords { wire, index, text });
    PICTURE_WORDS.put(ctx, &key, &words);
    Ok(())
}

pub(crate) struct Pdf {
    pub name: String,
    pub size: u64,
    label: String,
    seq: u64,
    index: u64,
}

// the largest PDF frame `seq` shows the model on `wire`, sized as the base64 its provider is sent
pub(crate) fn largest_pdf(
    ctx: &ExecCtx,
    thread: u64,
    seq: u64,
    wire: Wire,
) -> Result<Option<Pdf>, Error> {
    let key = (thread, seq);
    let pictures = PICTURES.get(ctx, &key)?.unwrap_or_default();
    let shown = PICTURES_SHOWN.get(ctx, &key)?.unwrap_or_default();
    let pdfs = shown
        .into_iter()
        .filter(|shown| shown.wire == wire && shown.media == model_wire::PDF);
    let pdfs = pdfs.filter_map(|shown| {
        let at = usize::try_from(shown.index).ok()?;
        let picture = pictures.get(at)?;
        let size = match shown.held {
            HeldPicture::Part(part) => ctx.blob_get(part)?.body.len() as u64,
            HeldPicture::Bytes { size, .. } => size.div_ceil(3) * 4,
        };
        Some(Pdf {
            name: picture.name.clone(),
            size,
            label: picture.label(),
            seq,
            index: shown.index,
        })
    });
    Ok(pdfs.max_by_key(|pdf| pdf.size))
}

// the PDF is words saying `why` from now on, and its frame stays
pub(crate) fn leave_out(
    ctx: &ExecCtx,
    thread: u64,
    wire: Wire,
    pdf: &Pdf,
    why: &str,
) -> Result<(), Error> {
    let key = (thread, pdf.seq);
    let mut shown = PICTURES_SHOWN.get(ctx, &key)?.unwrap_or_default();
    shown.retain(|shown| shown.wire != wire || shown.index != pdf.index);
    ctx.blob_release_lines(shown_line(thread, pdf.seq, pdf.index, wire));
    match shown.is_empty() {
        true => PICTURES_SHOWN.remove(ctx, &key),
        false => PICTURES_SHOWN.put(ctx, &key, &shown),
    }
    let text = format!("{}: not shown, {why}", pdf.label);
    keep_words(ctx, key, wire, pdf.index, text)
}

// what `Look` answers: what a model is shown of one picture a conversation keeps
pub(crate) fn looked(ctx: &QueryCtx, thread: u64, seq: u64, index: u64) -> Result<Vec<u8>, Error> {
    let pictures = PICTURES.get(ctx, &(thread, seq))?.unwrap_or_default();
    let seen = match usize::try_from(index).ok().and_then(|at| pictures.get(at)) {
        Some(picture) => look(ctx, thread, picture),
        None => Seen::Words(format!(
            "picture {index} of frame {seq}: not shown, as conversation {thread} no longer keeps it"
        )),
    };
    Ok(abi::encode(&seen))
}

pub(crate) fn marks(looks: &Looks) -> Vec<(String, BlobId)> {
    looks.values().flat_map(|looks| marks_of(looks)).collect()
}

pub(crate) fn marks_of(looks: &[Look]) -> Vec<(String, BlobId)> {
    looks
        .iter()
        .filter_map(|look| match look {
            Look::Image { part, .. } => Some((crate::reading::mark(part), *part)),
            Look::Words(_) | Look::Kept { .. } | Look::Sealed { .. } => None,
        })
        .collect()
}

fn shown_line(thread: u64, seq: u64, index: u64, wire: Wire) -> Vec<u8> {
    let line = [
        b"picture/".as_slice(),
        &seq.to_be_bytes(),
        &index.to_be_bytes(),
        &abi::encode(&wire),
    ]
    .concat();
    held_on(thread, &line)
}

pub(crate) fn let_go_through(ctx: &ExecCtx, thread: u64, through: u64) -> Result<(), Error> {
    for ((_, seq), pictures) in PICTURES_SHOWN.scan(ctx, PICTURES_SHOWN.prefix_of(&thread))? {
        if seq > through {
            continue;
        }
        for shown in &pictures {
            ctx.blob_release_lines(shown_line(thread, seq, shown.index, shown.wire));
        }
        PICTURES_SHOWN.remove(ctx, &(thread, seq));
    }
    for ((_, seq), _) in PICTURE_WORDS.scan(ctx, PICTURE_WORDS.prefix_of(&thread))? {
        if seq <= through {
            PICTURE_WORDS.remove(ctx, &(thread, seq));
        }
    }
    Ok(())
}

struct PictureAt {
    thread: u64,
    seq: u64,
    index: u64,
    wire: Wire,
}

#[derive(BorshSerialize, BorshDeserialize)]
enum Seen {
    File {
        label: String,
        media: String,
        size: u64,
        chunks: Vec<BlobId>,
    },
    Copy {
        label: String,
        media: String,
        bytes: Vec<u8>,
    },
    Words(String),
}

fn kept_look(
    ctx: &ExecCtx,
    at: PictureAt,
    picture: &Picture,
    hidden: Option<&Hidden>,
    kept: &[ShownPicture],
) -> Result<Look, Error> {
    if let PictureSource::Voice { sound, .. } = &picture.source {
        let said = crate::voices::said(ctx, sound);
        return Ok(Look::Words(crate::voices::told(&picture.label(), said)));
    }
    if let PictureSource::Blob { .. } = &picture.source {
        return Ok(Look::Words(format!(
            "{}: not shown, as it was taken before screenshots were sealed; take it again",
            picture.label()
        )));
    }
    if let PictureSource::Sealed {
        blob, agent, node, ..
    } = &picture.source
    {
        let label = picture.label();
        return Ok(match hidden {
            Some(hidden) => Look::Words(format!(
                "{label}: not shown, as the model refused a request with it: {}",
                hidden.why
            )),
            None => Look::Sealed {
                label,
                blob: *blob,
                agent: *agent,
                node: node.clone(),
            },
        });
    }
    if let Some(hidden) = hidden {
        return Ok(Look::Words(format!(
            "{}: not shown, as the model refused a request with it: {}",
            picture.label(),
            hidden.why
        )));
    }
    let shown_before = kept
        .iter()
        .find(|shown| shown.wire == at.wire && shown.index == at.index);
    if let Some(shown) = shown_before {
        let (label, media) = (shown.label.clone(), shown.media.clone());
        return Ok(match &shown.held {
            HeldPicture::Part(part) => Look::Image {
                label,
                media,
                part: *part,
            },
            HeldPicture::Bytes { blobs, .. } => Look::Kept {
                label,
                media,
                blobs: blobs.clone(),
            },
        });
    }
    let said_before = PICTURE_WORDS
        .get(ctx, &(at.thread, at.seq))?
        .unwrap_or_default()
        .into_iter()
        .find(|kept| kept.wire == at.wire && kept.index == at.index);
    Ok(Look::Words(match said_before {
        Some(said) => said.text,
        None => format!(
            "{}: not shown yet, as no validator's read of it came back; the next request has it read again",
            picture.label()
        ),
    }))
}

fn look(ctx: &QueryCtx, thread: u64, picture: &Picture) -> Seen {
    let label = picture.label();
    let words = |why: String| Seen::Words(format!("{label}: not shown, {why}"));
    let (file, read_at_head) = match source(ctx, thread, picture) {
        Ok(read) => read,
        Err(why) => return words(why),
    };
    let read = match read_at_head {
        true => ", read at the head as that snapshot is pruned",
        false => "",
    };
    let size = file.bytes.len() as u64;
    let as_it_is = |media: &str, said: String| Seen::File {
        label: format!("{label}: {said}"),
        media: media.to_owned(),
        size,
        chunks: file.chunks.clone(),
    };
    if is_pdf(&file.bytes) {
        let said = format!("{}, {}{read}", model_wire::PDF, amount(size));
        return as_it_is(model_wire::PDF, said);
    }
    let image = match image(&file.bytes) {
        Ok(image) => image,
        Err(why) => return words(why),
    };
    let media = image.format.media();
    let said = format!("{}{read}", described(media, size, image.side));
    match image.copy {
        None => as_it_is(media, said),
        Some(copy) => {
            let transparency = match copy.transparency_on_white {
                true => ", its transparency shown on white",
                false => "",
            };
            let (width, height) = copy.side;
            let media = Format::Jpeg.media();
            let copied = amount(copy.bytes.len() as u64);
            Seen::Copy {
                label: format!(
                    "{label}: {said}, shown as {media}, {copied}, {width}×{height} px{transparency}"
                ),
                media: media.to_owned(),
                bytes: copy.bytes,
            }
        }
    }
}

fn described(media: &str, size: u64, (width, height): (u32, u32)) -> String {
    format!("{media}, {}, {width}×{height} px", amount(size))
}

struct File {
    bytes: Vec<u8>,
    chunks: Vec<BlobId>,
}

// what a request shows of an image: the file itself, or the copy made of it
struct Image {
    format: Format,
    side: (u32, u32),
    copy: Option<Copied>,
}

struct Copied {
    bytes: Vec<u8>,
    side: (u32, u32),
    transparency_on_white: bool,
}

fn source(ctx: &QueryCtx, thread: u64, picture: &Picture) -> Result<(File, bool), String> {
    match &picture.source {
        PictureSource::File { path, snapshot }
        | PictureSource::PlainJpeg { path, snapshot, .. } => {
            file(ctx, thread, path, snapshot, &decoding_limits())
        }
        PictureSource::Blob { .. } => Err("it was taken before screenshots were sealed".into()),
        PictureSource::Sealed { .. } => {
            Err("it is sealed to the model nodes, which open it themselves".into())
        }
        PictureSource::Voice { .. } => Err("it is a voice, which transcripts writes down".into()),
    }
}

fn codec(format: Format) -> ImageFormat {
    match format {
        Format::Png => ImageFormat::Png,
        Format::Jpeg => ImageFormat::Jpeg,
        Format::Gif => ImageFormat::Gif,
        Format::Webp => ImageFormat::WebP,
    }
}

fn image(file: &[u8]) -> Result<Image, String> {
    let limits = decoding_limits();
    let size = file.len() as u64;
    let format = format(file).ok_or("it is not a png, jpeg, gif or webp image")?;
    if let Some((width, height)) = dimensions(file, format) {
        fits_a_side(width, height)?;
    }
    let mut reader = ::image::ImageReader::with_format(Cursor::new(file), codec(format));
    reader.limits(limits);
    let decoded = reader.decode().map_err(|error| {
        format!(
            "{}, it could not be read as an image: {error}",
            amount(size)
        )
    })?;
    let side = (decoded.width(), decoded.height());
    let copy = match (format, taken_whole(side, size)) {
        (Format::Jpeg, true) => None,
        (_, as_it_is) => {
            let copy = copied(&decoded)?;
            let spares_much = (copy.bytes.len() as u64) < size / 2;
            (!as_it_is || spares_much).then_some(copy)
        }
    };
    let sent = copy.as_ref().map_or(size, |copy| copy.bytes.len() as u64);
    fits_a_request(sent).map_err(|why| format!("{}, {why}", amount(sent)))?;
    Ok(Image { format, side, copy })
}

fn file(
    ctx: &QueryCtx,
    thread: u64,
    path: &str,
    snapshot: &BlobId,
    limits: &::image::Limits,
) -> Result<(File, bool), String> {
    let unread = |error: Error| format!("files answered {}", refusal(&error));
    let agent = match crate::threads::lasting(ctx, thread) {
        Ok(Some(owner)) => owner.agent,
        Ok(None) => return Err(format!("conversation {thread} is no longer kept")),
        Err(error) => return Err(unread(error)),
    };
    let pinned = stat(ctx, agent, path, Some(snapshot));
    let read_at_head = matches!(&pinned, Err(pruned) if pruned.code == code::NOT_FOUND);
    let (at, found) = match read_at_head {
        false => (Some(*snapshot), pinned.map_err(unread)?),
        true => {
            let head = resolved(ctx, agent, None).map_err(unread)?;
            let found = stat(ctx, agent, path, head.as_ref()).map_err(unread)?;
            (head, found)
        }
    };
    let Some(EntryInfo {
        node: Node::File { size, file, .. },
        ..
    }) = found
    else {
        let missing = match read_at_head {
            true => "it is no longer in files",
            false => "files holds no file there at that snapshot",
        };
        return Err(missing.to_owned());
    };
    fits(size, limits)?;
    let bytes = read_here(ctx, agent, path, at.as_ref()).map_err(unread)?;
    let (_, chunks) = chunks(ctx, agent, file).map_err(unread)?;
    Ok((File { bytes, chunks }, read_at_head))
}

fn fits(size: u64, limits: &::image::Limits) -> Result<(), String> {
    match limits.max_alloc.filter(|most| size > *most) {
        Some(most) => Err(format!(
            "{}, too large to read: the image decoder allocates at most {}",
            amount(size),
            amount(most)
        )),
        None => Ok(()),
    }
}

fn decoding_limits() -> ::image::Limits {
    let mut limits = ::image::Limits::default();
    limits.max_image_width = Some(LONGEST_SIDE);
    limits.max_image_height = Some(LONGEST_SIDE);
    limits
}

// Whether the model looks at every pixel of an image and its provider takes a file of that size. The
// network holds the file's bytes already, so a request then names the file as it is: a copy is another blob
// for every member, and a second loss on a JPEG. Only of another format is one made that is under half the
// file.
fn taken_whole((width, height): (u32, u32), size: u64) -> bool {
    let looked_at = width.max(height) <= LONGEST_SIDE_LOOKED_AT;
    looked_at && fits_a_request(size).is_ok()
}

fn copied(decoded: &DynamicImage) -> Result<Copied, String> {
    let longest = LONGEST_SIDE_LOOKED_AT;
    let fits = decoded.width().max(decoded.height()) <= longest;
    let scaled = match fits {
        true => Cow::Borrowed(decoded),
        false => Cow::Owned(decoded.thumbnail(longest, longest)),
    };
    let (flattened, transparency_on_white) = on_white(&scaled);
    let mut bytes = Vec::new();
    flattened
        .write_with_encoder(JpegEncoder::new(&mut bytes))
        .map_err(|error| format!("it could not be made a JPEG: {error}"))?;
    let side = flattened.dimensions();
    Ok(Copied {
        bytes,
        side,
        transparency_on_white,
    })
}

fn on_white(image: &DynamicImage) -> (RgbImage, bool) {
    match image.color().has_alpha() {
        false => (image.to_rgb8(), false),
        true => {
            let rgba = image.to_rgba8();
            let transparent = rgba.pixels().any(|pixel| pixel.0[3] < u8::MAX);
            let flattened = RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
                let [red, green, blue, alpha] = rgba.get_pixel(x, y).0;
                let opaque = u16::from(alpha);
                let over_white = |channel: u8| {
                    let blended = (u16::from(channel) * opaque + 255 * (255 - opaque)) / 255;
                    u8::try_from(blended).unwrap_or(u8::MAX)
                };
                Rgb([over_white(red), over_white(green), over_white(blue)])
            });
            (flattened, transparent)
        }
    }
}

pub(crate) fn amount(bytes: u64) -> String {
    let kilo = 1024;
    if bytes < kilo {
        return format!("{bytes} bytes");
    }
    if bytes < kilo * kilo {
        return format!("{} KB", bytes.div_ceil(kilo));
    }
    let tenths = (bytes * 10).div_ceil(kilo * kilo);
    format!("{}.{} MB", tenths / 10, tenths % 10)
}
