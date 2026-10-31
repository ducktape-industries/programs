//! What an agent sees: each image a message it hears carries, or `image_view` opens, kept as where
//! files holds it by the frame it came with, read and scaled once, when a request first shows it,
//! into a part blob later requests splice; or, where the model can't take it, a sentence saying why.
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::Cursor;

use ::image::{DynamicImage, ImageFormat, Rgb, RgbImage, codecs::jpeg::JpegEncoder};
use ::program::{BlobId, Error, ExecCtx, HashKind, code};
use base64::Engine;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use files::{EntryInfo, Node};

use crate::calls::refusal;
use crate::state::{CALL_PICTURES, HELD_PICTURES, HIDDEN, PICTURE_PARTS, PICTURES, WITHHELD};
use crate::tools::files::{read_all, resolved, stat};
use crate::turns::held_on;
use crate::{Frame, PART, Wire, wire};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Picture {
    pub name: String,
    pub path: String,
    pub snapshot: BlobId,
}

impl Picture {
    fn label(&self) -> String {
        let at = abi::hex(self.snapshot.digest());
        format!("{} (files {} at snapshot {at})", self.name, self.path)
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

pub(crate) enum Look {
    Image {
        label: String,
        media: String,
        part: BlobId,
    },
    Words(String),
}

pub(crate) type Looks = BTreeMap<u64, Vec<Look>>;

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

pub(crate) fn of_message(blocks: &[chat::Block]) -> Vec<Picture> {
    chat::every_block(blocks)
        .filter_map(|block| match block {
            chat::Block::Attachment(file) if file.content_type.starts_with("image/") => {
                Some(Picture {
                    name: file.name.clone(),
                    path: file.path.clone(),
                    snapshot: BlobId::Sha256(file.snapshot),
                })
            }
            chat::Block::Attachment(_)
            | chat::Block::Paragraph(_)
            | chat::Block::Code { .. }
            | chat::Block::Quote(_)
            | chat::Block::Divider
            | chat::Block::Notice(_)
            | chat::Block::Citations(_)
            | chat::Block::Details { .. } => None,
        })
        .collect()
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

pub(crate) fn dropped(ctx: &ExecCtx, thread: u64, call: &str) {
    CALL_PICTURES.remove(ctx, &(thread, call.to_owned()));
}

pub(crate) fn forked(ctx: &ExecCtx, from: u64, to: u64, frames: &[Frame]) -> Result<(), Error> {
    for frame in frames {
        if let Some(pictures) = PICTURES.get(ctx, &(from, frame.seq))? {
            PICTURES.put(ctx, &(to, frame.seq), &pictures);
        }
    }
    if let Some(hidden) = HIDDEN.get(ctx, &from)? {
        HIDDEN.put(ctx, &to, &hidden);
    }
    Ok(())
}

pub(crate) fn hide(ctx: &ExecCtx, thread: u64, why: &str) -> Result<bool, Error> {
    let held = PICTURES.scan(ctx, PICTURES.prefix_of(&thread))?;
    let newest = held.into_iter().map(|((_, seq), _)| seq).max();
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

pub(crate) fn marks(looks: &Looks) -> Vec<(String, BlobId)> {
    looks
        .values()
        .flatten()
        .filter_map(|look| match look {
            Look::Image { part, .. } => Some((crate::reading::mark(part), *part)),
            Look::Words(_) => None,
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
    Ok(())
}

struct PictureAt {
    thread: u64,
    seq: u64,
    index: u64,
    wire: Wire,
}

enum Seen {
    Image {
        label: String,
        media: &'static str,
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
    let (label, media, data) = match look(ctx, at.wire, picture, hidden) {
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

fn look(ctx: &ExecCtx, wire: Wire, picture: &Picture, hidden: Option<&Hidden>) -> Seen {
    let label = picture.label();
    if let Some(hidden) = hidden {
        let why = &hidden.why;
        return Seen::Words(format!(
            "{label}: not shown, as the model refused a request with it: {why}"
        ));
    }
    match image(ctx, wire, picture) {
        Ok(image) => {
            let (width, height) = image.side;
            let read = match image.read_at_head {
                true => ", read at the head as that snapshot is pruned",
                false => "",
            };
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
            Seen::Image { label, media, data }
        }
        Err(why) => Seen::Words(format!("{label}: not shown, {why}")),
    }
}

struct Image {
    format: Format,
    size: u64,
    side: (u32, u32),
    read_at_head: bool,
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

fn image(ctx: &ExecCtx, wire: Wire, picture: &Picture) -> Result<Image, String> {
    let unread = |error: Error| format!("files answered {}", refusal(&error));
    let pinned = stat(ctx, &picture.path, Some(&picture.snapshot));
    let read_at_head = matches!(&pinned, Err(pruned) if pruned.code == code::NOT_FOUND);
    let (at, found) = match read_at_head {
        false => (Some(picture.snapshot), pinned.map_err(unread)?),
        true => {
            let head = resolved(ctx, None).map_err(unread)?;
            let found = stat(ctx, &picture.path, head.as_ref()).map_err(unread)?;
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
    let limits = decoding_limits(wire);
    if let Some(most) = limits.max_alloc.filter(|most| size > *most) {
        return Err(format!(
            "{}, too large to read: the image decoder allocates at most {}",
            amount(size),
            amount(most)
        ));
    }
    let bytes = read_all(ctx, &picture.path, at.as_ref()).map_err(unread)?;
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
        read_at_head,
        shown,
    })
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
