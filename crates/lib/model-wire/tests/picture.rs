//! What a picture's own bytes say of it: a JPEG any reader takes is told from one of a rare coding and from
//! one cut short, and its sides are read whatever stands before its frame.
use model_wire::picture::{Format, dimensions, plain_jpeg};

const BASELINE: u8 = 0xC0;
const PROGRESSIVE: u8 = 0xC2;
const ARITHMETIC: u8 = 0xC9;

fn jpeg(coding: u8, bits: u8, colours: u8) -> Vec<u8> {
    let comment = [0xFF, 0xFE, 0, 4, 0xFF, 0xC0];
    let frame = [0xFF, coding, 0, 11, bits, 0, 40, 0, 64, colours, 1, 0x11, 0];
    let scan = [0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0, 0x5A];
    let parts: [&[u8]; 5] = [&[0xFF, 0xD8], &comment, &frame, &scan, &[0xFF, 0xD9]];
    parts.concat()
}

#[test]
fn a_jpeg_any_reader_takes_is_plain_and_one_of_a_rare_coding_is_not() {
    for (coding, bits, colours, plain) in [
        (BASELINE, 8, 1, true),
        (BASELINE, 8, 3, true),
        (PROGRESSIVE, 8, 3, true),
        (ARITHMETIC, 8, 3, false),
        (BASELINE, 12, 3, false),
        (BASELINE, 8, 4, false),
    ] {
        let bytes = jpeg(coding, bits, colours);
        assert_eq!(dimensions(&bytes, Format::Jpeg), Some((64, 40)));
        assert_eq!(
            plain_jpeg(&bytes),
            plain,
            "{coding:#x}, {bits} bits, {colours}"
        );
    }
}

#[test]
fn a_jpeg_seen_another_way_than_it_is_kept_is_not_plain() {
    let little: fn(u16) -> [u8; 2] = u16::to_le_bytes;
    let big: fn(u16) -> [u8; 2] = u16::to_be_bytes;
    let whole = jpeg(BASELINE, 8, 3);
    let of = |order: &[u8], two: fn(u16) -> [u8; 2], begins: &[u8], turn: u16| {
        let made = [two(0x10F), two(2), two(0), two(0), two(0), two(0)].concat();
        let turned = [two(0x112), two(3), two(0), two(0), two(turn), two(0)].concat();
        let part = [b"Exif\0\0", order, begins, &two(2), &made, &turned].concat();
        let len = (part.len() as u16 + 2).to_be_bytes();
        [&whole[..2], &[0xFF, 0xE1], &len, &part, &whole[2..]].concat()
    };
    for turn in 1..=8 {
        let of_little = of(b"II*\0", little, &[8, 0, 0, 0], turn);
        let of_big = of(b"MM\0*", big, &[0, 0, 0, 8], turn);
        for bytes in [of_little, of_big] {
            assert_eq!(dimensions(&bytes, Format::Jpeg), Some((64, 40)));
            assert_eq!(plain_jpeg(&bytes), turn == 1, "{turn}");
        }
    }
}

#[test]
fn a_jpeg_that_says_its_height_after_its_picture_is_not_plain() {
    let mut later = jpeg(BASELINE, 8, 3);
    let height = later.windows(2).position(|at| at == [0, 40]).unwrap();
    later[height + 1] = 0;
    assert_eq!(dimensions(&later, Format::Jpeg), Some((64, 0)));
    assert!(!plain_jpeg(&later));
}

#[test]
fn a_jpeg_cut_short_is_not_plain_nor_is_another_format() {
    let whole = jpeg(BASELINE, 8, 3);
    for end in 0..whole.len() {
        assert!(!plain_jpeg(&whole[..end]), "the first {end} bytes");
    }
    assert!(!plain_jpeg(b"\x89PNG\r\n\x1a\n\xFF\xD9"));
}
