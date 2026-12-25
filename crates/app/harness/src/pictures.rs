//! What an agent sees: each image a message carries, `image_view` opens or a workspace answers, kept
//! as its source (a files snapshot or a blob held for the conversation) by its frame, read and scaled
//! once through `$reads` into a part blob later requests splice; or, where the model can't, words.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;

use ::image::{DynamicImage, ImageFormat, Rgb, RgbImage, codecs::jpeg::JpegEncoder};
use ::program::{BlobId, Ctx, Error, ExecCtx, HashKind, QueryCtx, Range, all, code};
use abi::role::reads;
use base64::Engine;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use files_contract::{EntryInfo, Node};

use crate::calls::refusal;
use crate::state::{
    CALL_PICTURES, HELD_PICTURES, HIDDEN, LOOKING, PICTURE_PARTS, PICTURE_WORDS, PICTURES, RUNNING,
    THREADS, WITHHELD,
};
use crate::tools::files::{read_here, resolved, stat};
use crate::turns::held_on;
use crate::{Frame, PART, ThreadRow, Wire, wire};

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
}

impl Picture {
    pub(crate) fn label(&self) -> String {
        match &self.source {
            PictureSource::File { path, snapshot }
            | PictureSource::Voice { path, snapshot, .. } => {
                let at = abi::hex(snapshot.digest());
                format!("{} (files {path} at snapshot {at})", self.name)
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

// the pictures up to frame `through` that the model refused a request over, in its words
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Hidden {
    pub through: u64,
    pub why: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PicturePart {
    pub wire: Wire,
    pub index: u64,
    pub label: String,
    pub media: String,
    pub part: BlobId,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl Format {
    pub(crate) fn media(self) -> &'static str {
        match self {
            Format::Png => "image/png",
            Format::Jpeg => "image/jpeg",
            Format::Gif => "image/gif",
            Format::Webp => "image/webp",
        }
    }

    pub(crate) fn extension(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpeg => "jpg",
            Format::Gif => "gif",
            Format::Webp => "webp",
        }
    }

    fn codec(self) -> ImageFormat {
        match self {
            Format::Png => ImageFormat::Png,
            Format::Jpeg => ImageFormat::Jpeg,
            Format::Gif => ImageFormat::Gif,
            Format::Webp => ImageFormat::WebP,
        }
    }
}

pub(crate) fn is_pdf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-")
}

pub(crate) fn format(bytes: &[u8]) -> Option<Format> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(Format::Png);
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(Format::Jpeg);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(Format::Gif);
    }
    let webp = bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(&b"WEBP"[..]);
    webp.then_some(Format::Webp)
}

fn be16(bytes: &[u8], at: usize) -> Option<u32> {
    let pair = bytes.get(at..at + 2)?;
    Some((u32::from(pair[0]) << 8) | u32::from(pair[1]))
}

fn le16(bytes: &[u8], at: usize) -> Option<u32> {
    let pair = bytes.get(at..at + 2)?;
    Some((u32::from(pair[1]) << 8) | u32::from(pair[0]))
}

fn le24(bytes: &[u8], at: usize) -> Option<u32> {
    Some(le16(bytes, at)? | (u32::from(*bytes.get(at + 2)?) << 16))
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some((be16(bytes, at)? << 16) | be16(bytes, at + 2)?)
}

fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(le16(bytes, at)? | (le16(bytes, at + 2)? << 16))
}

pub(crate) fn dimensions(bytes: &[u8], format: Format) -> Option<(u32, u32)> {
    match format {
        Format::Png => match bytes.get(12..16)? == b"IHDR" {
            true => Some((be32(bytes, 16)?, be32(bytes, 20)?)),
            false => None,
        },
        Format::Gif => Some((le16(bytes, 6)?, le16(bytes, 8)?)),
        Format::Jpeg => jpeg(bytes),
        Format::Webp => webp(bytes),
    }
}

fn jpeg(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        match marker {
            0xFF => at += 1,
            0x01 | 0xD0..=0xD7 => at += 2,
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                return Some((be16(bytes, at + 7)?, be16(bytes, at + 5)?));
            }
            _ => at += 2 + be16(bytes, at + 2)? as usize,
        }
    }
}

fn webp(bytes: &[u8]) -> Option<(u32, u32)> {
    match bytes.get(12..16)? {
        b"VP8 " => Some((le16(bytes, 26)? & 0x3FFF, le16(bytes, 28)? & 0x3FFF)),
        b"VP8L" => {
            let bits = le32(bytes, 21)?;
            Some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1))
        }
        b"VP8X" => Some((le24(bytes, 24)? + 1, le24(bytes, 27)? + 1)),
        _ => None,
    }
}

pub(crate) fn of_message(
    blocks: &[conversations_contract::Block],
    voices: &[conversations_contract::Voice],
) -> Vec<Picture> {
    conversations_contract::every_block(blocks)
        .filter_map(|block| match block {
            conversations_contract::Block::Attachment(file) => {
                sent_as(file, voices).map(|source| Picture {
                    name: file.name.clone(),
                    source,
                })
            }
            conversations_contract::Block::Paragraph(_)
            | conversations_contract::Block::Code { .. }
            | conversations_contract::Block::Quote(_)
            | conversations_contract::Block::Divider
            | conversations_contract::Block::Notice(_)
            | conversations_contract::Block::Citations(_)
            | conversations_contract::Block::Details { .. } => None,
        })
        .collect()
}

fn sent_as(
    file: &conversations_contract::message::Attachment,
    voices: &[conversations_contract::Voice],
) -> Option<PictureSource> {
    let path = file.path.clone();
    let snapshot = BlobId::Sha256(file.snapshot);
    let voice = voices.iter().find(|voice| voice.file == *file);
    match voice {
        Some(voice) => Some(PictureSource::Voice {
            path,
            snapshot,
            sound: voice.sound.clone(),
        }),
        None => file
            .content_type
            .starts_with("image/")
            .then_some(PictureSource::File { path, snapshot }),
    }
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
        if WITHHELD.has(ctx, &(thread, frame.seq)) {
            continue;
        }
        let Some(pictures) = PICTURES.get(ctx, &(thread, frame.seq))? else {
            continue;
        };
        let refused = hidden.as_ref().filter(|hidden| frame.seq <= hidden.through);
        let key = (thread, frame.seq);
        let (mut kept, other_wires): (Vec<PicturePart>, Vec<PicturePart>) = PICTURE_PARTS
            .get(ctx, &key)?
            .unwrap_or_default()
            .into_iter()
            .partition(|part| part.wire == wire);
        for part in &other_wires {
            ctx.blob_release_lines(part_line(thread, frame.seq, part.index, part.wire));
        }
        let kept_before = kept.len();
        let mut shown = Vec::new();
        for (index, picture) in (0u64..).zip(&pictures) {
            let at = PictureAt {
                thread,
                seq: frame.seq,
                index,
                wire,
            };
            shown.push(kept_look(ctx, at, picture, refused, &mut kept)?);
        }
        let kept_more = kept.len() > kept_before;
        let dropped_wires = !other_wires.is_empty();
        let keeps_none = kept.is_empty();
        if kept_more {
            PICTURE_PARTS.put(ctx, &key, &kept);
        } else if dropped_wires {
            if keeps_none {
                PICTURE_PARTS.remove(ctx, &key);
            } else {
                PICTURE_PARTS.put(ctx, &key, &kept);
            }
        }
        looks.insert(frame.seq, shown);
    }
    Ok(looks)
}

// whether a read this conversation's next request waits on, of its pictures (`show`) or its files
// (`copies::take_for`), is still out: one this code made; an older one a harness update cut off
// is let go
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

// the pictures of the frames a request reads afresh that keep neither a part nor words for `wire`,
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
        if refused || WITHHELD.has(ctx, &(thread.id, seq)) {
            continue;
        }
        let key = (thread.id, seq);
        let parts = PICTURE_PARTS.get(ctx, &key)?.unwrap_or_default();
        let words = PICTURE_WORDS.get(ctx, &key)?.unwrap_or_default();
        for (index, picture) in (0u64..).zip(&pictures) {
            if !matches!(picture.source, PictureSource::File { .. }) {
                continue;
            }
            let imaged = parts
                .iter()
                .any(|part| part.wire == wire && part.index == index);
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

// each picture read and scaled off the block path, `$reads` asking harness `Look`, and what it
// answers kept: the image as the part every request that shows it splices, else its words
pub(crate) async fn show(
    ctx: &Ctx,
    thread: u64,
    wire: Wire,
    unshown: Vec<Unshown>,
) -> Result<(), Error> {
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

// what a picture reads as where its read trapped, as past the fuel one read may burn: every member
// would do that work again in the block, so the block never does. Any other refusal tells of the
// member that answered, or that none did, never of the picture, so the frame reads it then
fn unread(ctx: &ExecCtx, thread: u64, at: &Unshown, error: &Error) -> Result<Option<Seen>, Error> {
    let pictures = PICTURES.get(ctx, &(thread, at.seq))?.unwrap_or_default();
    let picture = usize::try_from(at.index)
        .ok()
        .and_then(|index| pictures.get(index));
    Ok(picture.map(|picture| {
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

fn keep_seen(
    ctx: &ExecCtx,
    thread: u64,
    wire: Wire,
    at: &Unshown,
    seen: Seen,
) -> Result<(), Error> {
    let open = THREADS.get(ctx, &thread)?.is_some_and(|row| !row.closed);
    let hidden = HIDDEN
        .get(ctx, &thread)?
        .is_some_and(|hidden| at.seq <= hidden.through);
    if !open || hidden {
        return Ok(());
    }
    let key = (thread, at.seq);
    let text = match seen {
        Seen::Image { label, media, data } => {
            let mut kept = PICTURE_PARTS.get(ctx, &key)?.unwrap_or_default();
            let shown = kept
                .iter()
                .any(|part| part.wire == wire && part.index == at.index);
            if !shown {
                let line = part_line(thread, at.seq, at.index, wire);
                let part = ctx.blob_put_on(HashKind::Sha256, PART, data.into_bytes(), line)?;
                kept.push(PicturePart {
                    wire,
                    index: at.index,
                    label,
                    media,
                    part,
                });
                PICTURE_PARTS.put(ctx, &key, &kept);
            }
            return Ok(());
        }
        Seen::Words(text) => text,
    };
    keep_words(ctx, key, wire, at.index, text)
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

// the largest PDF frame `seq` shows the model on `wire`, sized as the request carries it
pub(crate) fn largest_pdf(
    ctx: &ExecCtx,
    thread: u64,
    seq: u64,
    wire: Wire,
) -> Result<Option<Pdf>, Error> {
    let key = (thread, seq);
    let pictures = PICTURES.get(ctx, &key)?.unwrap_or_default();
    let parts = PICTURE_PARTS.get(ctx, &key)?.unwrap_or_default();
    let shown = parts
        .into_iter()
        .filter(|part| part.wire == wire && part.media == model_wire::PDF);
    let pdfs = shown.filter_map(|part| {
        let at = usize::try_from(part.index).ok()?;
        let picture = pictures.get(at)?;
        let held = ctx.blob_get(part.part)?;
        Some(Pdf {
            name: picture.name.clone(),
            size: held.body.len() as u64,
            label: picture.label(),
            seq,
            index: part.index,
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
    let mut parts = PICTURE_PARTS.get(ctx, &key)?.unwrap_or_default();
    parts.retain(|part| part.wire != wire || part.index != pdf.index);
    ctx.blob_release_lines(part_line(thread, pdf.seq, pdf.index, wire));
    match parts.is_empty() {
        true => PICTURE_PARTS.remove(ctx, &key),
        false => PICTURE_PARTS.put(ctx, &key, &parts),
    }
    let text = format!("{}: not shown, {why}", pdf.label);
    keep_words(ctx, key, wire, pdf.index, text)
}

// what `Look` answers: what the model on `wire` is shown of one picture a conversation keeps
pub(crate) fn looked(
    ctx: &QueryCtx,
    thread: u64,
    seq: u64,
    index: u64,
    wire: Wire,
) -> Result<Vec<u8>, Error> {
    let pictures = PICTURES.get(ctx, &(thread, seq))?.unwrap_or_default();
    let seen = match usize::try_from(index).ok().and_then(|at| pictures.get(at)) {
        Some(picture) => look(ctx, thread, wire, picture, None),
        None => Seen::Words(format!(
            "picture {index} of frame {seq}: not shown, as conversation {thread} no longer keeps it"
        )),
    };
    Ok(abi::encode(&seen))
}

pub(crate) fn marks(looks: &Looks) -> Vec<(String, BlobId)> {
    looks
        .values()
        .flatten()
        .filter_map(|look| match look {
            Look::Image { part, .. } => Some((crate::reading::mark(part), *part)),
            Look::Words(_) | Look::Sealed { .. } => None,
        })
        .collect()
}

fn part_line(thread: u64, seq: u64, index: u64, wire: Wire) -> Vec<u8> {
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
    for ((_, seq), parts) in PICTURE_PARTS.scan(ctx, PICTURE_PARTS.prefix_of(&thread))? {
        if seq > through {
            continue;
        }
        for part in &parts {
            ctx.blob_release_lines(part_line(thread, seq, part.index, part.wire));
        }
        PICTURE_PARTS.remove(ctx, &(thread, seq));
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
    Image {
        label: String,
        media: String,
        data: String,
    },
    Words(String),
}

fn kept_look(
    ctx: &ExecCtx,
    at: PictureAt,
    picture: &Picture,
    hidden: Option<&Hidden>,
    kept: &mut Vec<PicturePart>,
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
    let shown_before = kept
        .iter()
        .find(|part| part.wire == at.wire && part.index == at.index)
        .filter(|_| hidden.is_none());
    if let Some(part) = shown_before {
        return Ok(Look::Image {
            label: part.label.clone(),
            media: part.media.clone(),
            part: part.part,
        });
    }
    let said_before = match hidden {
        Some(_) => None,
        None => PICTURE_WORDS
            .get(ctx, &(at.thread, at.seq))?
            .unwrap_or_default()
            .into_iter()
            .find(|kept| kept.wire == at.wire && kept.index == at.index),
    };
    if let Some(said) = said_before {
        return Ok(Look::Words(said.text));
    }
    let (label, media, data) = match look(ctx, at.thread, at.wire, picture, hidden) {
        Seen::Image { label, media, data } => (label, media, data),
        Seen::Words(text) => return Ok(Look::Words(text)),
    };
    let line = part_line(at.thread, at.seq, at.index, at.wire);
    let part = ctx.blob_put_on(HashKind::Sha256, PART, data.into_bytes(), line)?;
    kept.push(PicturePart {
        wire: at.wire,
        index: at.index,
        label: label.clone(),
        media: media.to_owned(),
        part,
    });
    Ok(Look::Image {
        label,
        media: media.to_owned(),
        part,
    })
}

fn look(
    ctx: &QueryCtx,
    thread: u64,
    wire: Wire,
    picture: &Picture,
    hidden: Option<&Hidden>,
) -> Seen {
    let label = picture.label();
    if let Some(hidden) = hidden {
        let why = &hidden.why;
        return Seen::Words(format!(
            "{label}: not shown, as the model refused a request with it: {why}"
        ));
    }
    let (bytes, size, read_at_head) = match source(ctx, thread, wire, picture) {
        Ok(read) => read,
        Err(why) => return Seen::Words(format!("{label}: not shown, {why}")),
    };
    let read = match read_at_head {
        true => ", read at the head as that snapshot is pruned",
        false => "",
    };
    if is_pdf(&bytes) {
        return Seen::Image {
            label: format!("{label}: {}, {}{read}", model_wire::PDF, amount(size)),
            media: model_wire::PDF.to_owned(),
            data: base64::engine::general_purpose::STANDARD.encode(&bytes),
        };
    }
    match image(wire, bytes, size) {
        Ok(image) => {
            let (width, height) = image.side;
            let file_media = image.format.media();
            let file = format!(
                "{file_media}, {}, {width}×{height} px{read}",
                amount(image.size)
            );
            let (label, media, bytes) = match image.shown {
                Shown::TheFile(bytes) => (format!("{label}: {file}"), file_media, bytes),
                Shown::Jpeg {
                    bytes,
                    side: (width, height),
                    transparency_on_white,
                } => {
                    let transparency = match transparency_on_white {
                        true => ", its transparency shown on white",
                        false => "",
                    };
                    let media = Format::Jpeg.media();
                    let size = amount(bytes.len() as u64);
                    let label = format!(
                        "{label}: {file}, shown as {media}, {size}, {width}×{height} px{transparency}"
                    );
                    (label, media, bytes)
                }
            };
            let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
            let media = media.to_owned();
            Seen::Image { label, media, data }
        }
        Err(why) => Seen::Words(format!("{label}: not shown, {why}")),
    }
}

struct Image {
    format: Format,
    size: u64,
    side: (u32, u32),
    shown: Shown,
}

enum Shown {
    TheFile(Vec<u8>),
    Jpeg {
        bytes: Vec<u8>,
        side: (u32, u32),
        transparency_on_white: bool,
    },
}

fn source(
    ctx: &QueryCtx,
    thread: u64,
    wire: Wire,
    picture: &Picture,
) -> Result<(Vec<u8>, u64, bool), String> {
    match &picture.source {
        PictureSource::File { path, snapshot } => {
            file(ctx, thread, path, snapshot, &decoding_limits(wire))
        }
        PictureSource::Blob { .. } => Err("it was taken before screenshots were sealed".into()),
        PictureSource::Sealed { .. } => {
            Err("it is sealed to the model nodes, which open it themselves".into())
        }
        PictureSource::Voice { .. } => Err("it is a voice, which transcripts writes down".into()),
    }
}

fn image(wire: Wire, bytes: Vec<u8>, size: u64) -> Result<Image, String> {
    let limits = decoding_limits(wire);
    let format = format(&bytes).ok_or("it is not a png, jpeg, gif or webp image")?;
    if let Some((width, height)) = dimensions(&bytes, format) {
        wire::image_side(wire, width, height)?;
    }
    let mut reader =
        ::image::ImageReader::with_format(Cursor::new(bytes.as_slice()), format.codec());
    reader.limits(limits);
    let decoded = reader.decode().map_err(|error| {
        format!(
            "{}, it could not be read as an image: {error}",
            amount(size)
        )
    })?;
    let side = (decoded.width(), decoded.height());
    let shown = shown(wire, bytes, &decoded)?;
    let sent = match &shown {
        Shown::TheFile(bytes) | Shown::Jpeg { bytes, .. } => bytes,
    };
    let sent_size = sent.len() as u64;
    wire::image_size(wire, sent_size).map_err(|why| format!("{}, {why}", amount(sent_size)))?;
    Ok(Image {
        format,
        size,
        side,
        shown,
    })
}

fn file(
    ctx: &QueryCtx,
    thread: u64,
    path: &str,
    snapshot: &BlobId,
    limits: &::image::Limits,
) -> Result<(Vec<u8>, u64, bool), String> {
    let unread = |error: Error| format!("files answered {}", refusal(&error));
    let agent = match crate::state::THREADS.get(ctx, &thread) {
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
        node: Node::File { size, .. },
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
    Ok((bytes, size, read_at_head))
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

fn decoding_limits(wire: Wire) -> ::image::Limits {
    let side = wire::longest_image_side_taken(wire);
    let mut limits = ::image::Limits::default();
    limits.max_image_width = Some(side);
    limits.max_image_height = Some(side);
    limits
}

fn shown(wire: Wire, file: Vec<u8>, decoded: &DynamicImage) -> Result<Shown, String> {
    let longest = wire::longest_image_side_looked_at(wire);
    let fits = decoded.width().max(decoded.height()) <= longest;
    let scaled = match fits {
        true => Cow::Borrowed(decoded),
        false => Cow::Owned(decoded.thumbnail(longest, longest)),
    };
    let (flattened, transparency_on_white) = on_white(&scaled);
    let mut jpeg = Vec::new();
    flattened
        .write_with_encoder(JpegEncoder::new(&mut jpeg))
        .map_err(|error| format!("it could not be made a JPEG: {error}"))?;
    let the_file_is_fewer_bytes = fits && file.len() <= jpeg.len();
    match the_file_is_fewer_bytes {
        true => Ok(Shown::TheFile(file)),
        false => Ok(Shown::Jpeg {
            bytes: jpeg,
            side: flattened.dimensions(),
            transparency_on_white,
        }),
    }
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
