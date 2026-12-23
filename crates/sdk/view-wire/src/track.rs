//! What a call's live tracks carry, for good: a picture's objects and a voice's. A track keeps one
//! format; another one is a track of its own, which a reader built before never asks for.

/// A picture track, [`Node::Camera`](crate::Node::Camera)'s or [`Node::Screen`](crate::Node::Screen)'s
/// `publish`: stream mode. A group opens at a keyframe and ends, with an empty object, when the next
/// keyframe comes. A picture is one or more objects, each a [`PicturePart`]; the parts in order are
/// one H.264 access unit, Annex B, Constrained Baseline with no reordering, the parameter sets in
/// front of every keyframe. A reader that misses a part drops that picture and waits for a keyframe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PicturePart<'a> {
    pub at_ms: u32,
    pub keyframe: bool,
    pub last: bool,
    pub part: u8,
    pub bytes: &'a [u8],
}

/// Why an object is no part of a picture this build shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// It ends inside its head.
    Cut,
    /// It says a format this build does not know: the piece that plays it is
    /// [`MediaStatus::Unsupported`](crate::MediaStatus::Unsupported).
    Format(u8),
}

const PICTURE_HEAD: usize = 6;

impl<'a> PicturePart<'a> {
    pub const HEAD: usize = PICTURE_HEAD;
    pub const MOST: usize = 60 * 1024;
    const KEYFRAME: u8 = 1;
    const LAST: u8 = 2;
    const FORMAT_SHIFT: u32 = 4;
    const H264: u8 = 0;

    pub fn write(&self) -> Vec<u8> {
        let mut object = Vec::with_capacity(Self::HEAD + self.bytes.len());
        object.extend_from_slice(&self.at_ms.to_le_bytes());
        let keyframe = u8::from(self.keyframe) * Self::KEYFRAME;
        let last = u8::from(self.last) * Self::LAST;
        object.push(keyframe | last);
        object.push(self.part);
        object.extend_from_slice(self.bytes);
        object
    }

    pub fn read(object: &'a [u8]) -> Result<Self, Unread> {
        let Some((head, bytes)) = object.split_first_chunk::<PICTURE_HEAD>() else {
            return Err(Unread::Cut);
        };
        let [a, b, c, d, flags, part] = *head;
        match flags >> Self::FORMAT_SHIFT {
            Self::H264 => Ok(Self {
                at_ms: u32::from_le_bytes([a, b, c, d]),
                keyframe: flags & Self::KEYFRAME != 0,
                last: flags & Self::LAST != 0,
                part,
                bytes,
            }),
            format => Err(Unread::Format(format)),
        }
    }
}

pub const VOICE_PACKETS_A_GROUP: u32 = 50;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_part_is_the_bytes_installed_apps_read() {
        let part = PicturePart {
            at_ms: 0x0102_0304,
            keyframe: true,
            last: true,
            part: 7,
            bytes: &[9, 8],
        };
        let object = part.write();
        assert_eq!(object, [4, 3, 2, 1, 3, 7, 9, 8]);
        assert_eq!(PicturePart::read(&object), Ok(part));
    }

    #[test]
    fn a_format_a_later_build_sends_is_told_from_a_cut_object() {
        let mut object = [4, 3, 2, 1, 3, 7, 9, 8];
        object[4] |= 2 << 4;
        assert_eq!(PicturePart::read(&object), Err(Unread::Format(2)));
        assert_eq!(PicturePart::read(&object[..5]), Err(Unread::Cut));
    }
}
