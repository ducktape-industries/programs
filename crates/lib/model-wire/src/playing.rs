//! What a film or a sound is, by its own first bytes, whoever holds it. A film's name and the type it was sent
//! with say it less surely: a phone's recording often comes as `application/octet-stream`.

/// How many of a file's first bytes `playing` reads.
pub const PLAYING_BYTES: u64 = 64;

/// The brands of a sound alone in the box format that mp4 and QuickTime share.
const SOUND_BRANDS: [&[u8]; 3] = [b"M4A ", b"M4B ", b"M4P "];
/// Those of a picture in it.
const PICTURE_BRANDS: [&[u8]; 8] = [
    b"heic", b"heix", b"heim", b"heis", b"mif1", b"msf1", b"avif", b"avis",
];

/// The media type of a film or a sound. None: it is neither, or of a kind not told apart here.
pub fn playing(bytes: &[u8]) -> Option<&'static str> {
    if bytes.get(4..8) == Some(b"ftyp") {
        let brand = bytes.get(8..12)?;
        return match brand {
            b"qt  " => Some("video/quicktime"),
            sound if SOUND_BRANDS.contains(&sound) => Some("audio/mp4"),
            picture if PICTURE_BRANDS.contains(&picture) => None,
            _ => Some("video/mp4"),
        };
    }
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        let is_webm = bytes.windows(4).any(|word| word == b"webm");
        return is_webm.then_some("video/webm");
    }
    if bytes.starts_with(b"RIFF") {
        let is_wave = bytes.get(8..12) == Some(b"WAVE");
        return is_wave.then_some("audio/wav");
    }
    if bytes.starts_with(b"OggS") {
        return Some("audio/ogg");
    }
    if bytes.starts_with(b"fLaC") {
        return Some("audio/flac");
    }
    if bytes.starts_with(b"ID3") {
        return Some("audio/mpeg");
    }
    // a frame's twelve bits of sync, then its layer: 0 is AAC's, 1 is MP3's
    match (bytes.first()?, bytes.get(1)? & 0xF6) {
        (0xFF, 0xF0) => Some("audio/aac"),
        (0xFF, 0xF2) => Some("audio/mpeg"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_of(brand: &[u8]) -> Vec<u8> {
        [&[0, 0, 0, 20], b"ftyp".as_slice(), brand, &[0; 8]].concat()
    }

    #[test]
    fn a_film_or_a_sound_is_told_by_its_first_bytes() {
        assert_eq!(playing(&box_of(b"qt  ")), Some("video/quicktime"));
        assert_eq!(playing(&box_of(b"isom")), Some("video/mp4"));
        assert_eq!(playing(&box_of(b"mp42")), Some("video/mp4"));
        assert_eq!(playing(&box_of(b"M4A ")), Some("audio/mp4"));
        let webm = b"\x1A\x45\xDF\xA3\x9F\x42\x86\x81\x01\x42\x82\x84webm";
        assert_eq!(playing(webm), Some("video/webm"));
        assert_eq!(playing(b"RIFF\x24\0\0\0WAVEfmt "), Some("audio/wav"));
        assert_eq!(playing(b"OggS\0\x02"), Some("audio/ogg"));
        assert_eq!(playing(b"fLaC\0"), Some("audio/flac"));
        assert_eq!(playing(b"ID3\x04"), Some("audio/mpeg"));
        assert_eq!(playing(&[0xFF, 0xFB, 0x90]), Some("audio/mpeg"));
        assert_eq!(playing(&[0xFF, 0xF1, 0x50]), Some("audio/aac"));
    }

    #[test]
    fn a_picture_a_document_and_what_is_not_known_play_nothing() {
        assert_eq!(playing(&box_of(b"heic")), None);
        assert_eq!(playing(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), None);
        assert_eq!(playing(&[0xFF, 0xD8, 0xFF, 0xE0]), None);
        assert_eq!(playing(b"RIFF\x24\0\0\0WEBPVP8 "), None);
        assert_eq!(playing(b"%PDF-1.7"), None);
        let matroska = b"\x1A\x45\xDF\xA3\xA3\x42\x82\x88matroska";
        assert_eq!(playing(matroska), None);
        assert_eq!(playing(b""), None);
    }
}
