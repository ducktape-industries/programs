//! What a picture's own first bytes say of it, whoever holds it: its format, and its sides in pixels.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl Format {
    pub fn media(self) -> &'static str {
        match self {
            Format::Png => "image/png",
            Format::Jpeg => "image/jpeg",
            Format::Gif => "image/gif",
            Format::Webp => "image/webp",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpeg => "jpg",
            Format::Gif => "gif",
            Format::Webp => "webp",
        }
    }
}

/// How many of a file's first bytes `format` reads.
pub const FORMAT_BYTES: u64 = 12;

pub fn format(bytes: &[u8]) -> Option<Format> {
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

pub fn dimensions(bytes: &[u8], format: Format) -> Option<(u32, u32)> {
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
    let frame = jpeg_frame(bytes)?;
    Some((be16(bytes, frame + 7)?, be16(bytes, frame + 5)?))
}

/// Whether these bytes are a JPEG any reader of JPEGs takes, as far as they say it themselves: baseline or
/// progressive, eight bits a sample, in grey or three colours, its sides said before its picture, and closed
/// by its end marker, which a file cut short, as one still being written, is not.
pub fn plain_jpeg(bytes: &[u8]) -> bool {
    let frame = match format(bytes) {
        Some(Format::Jpeg) => jpeg_frame(bytes),
        _ => None,
    };
    let Some(frame) = frame else {
        return false;
    };
    let said = |at: usize| bytes.get(frame + at).copied();
    let coded = matches!(said(1), Some(0xC0 | 0xC2));
    let sampled = said(4) == Some(8);
    let coloured = matches!(said(9), Some(1 | 3));
    let sized = matches!(jpeg(bytes), Some((1.., 1..)));
    coded && sampled && coloured && sized && bytes.ends_with(&[0xFF, 0xD9])
}

// where the header of a JPEG's frame starts
fn jpeg_frame(bytes: &[u8]) -> Option<usize> {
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
                return Some(at);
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
