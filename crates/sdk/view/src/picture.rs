//! What picture a file's first bytes hold: the raster formats every host
//! decodes or an SVG, each picture's width and height as its header says,
//! and the size it draws at in the room it has.
use crate::{Div, ImageFormat, Img, ParentElement, Styled, div, px};

// PNG, JPEG, GIF, WebP and BMP; `None` for anything else, an SVG included.
pub fn picture_format(bytes: &[u8]) -> Option<ImageFormat> {
    match bytes {
        [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, ..] => Some(ImageFormat::Png),
        [0xff, 0xd8, 0xff, ..] => Some(ImageFormat::Jpeg),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some(ImageFormat::Gif),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some(ImageFormat::Webp),
        [b'B', b'M', _, _, _, _, 0, 0, 0, 0, ..] => Some(ImageFormat::Bmp),
        _ => None,
    }
}

// The picture the bytes hold: a raster format `picture_format` tells, or an
// SVG that names its size.
pub fn format_of(bytes: &[u8]) -> Option<ImageFormat> {
    picture_format(bytes).or_else(|| svg_size(bytes).map(|_| ImageFormat::Svg))
}

// A picture's width and height in pixels, as its header names them: a
// PNG's IHDR, a GIF's logical screen, a BMP's info header, a JPEG's frame
// (SOFn), a WebP's VP8, VP8L or VP8X chunk, an SVG's root element. `None`
// where it names none, or a side of zero. A JPEG a camera wrote on its side,
// as its EXIF orientation says, has the size it is drawn at: upright.
pub fn picture_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let size = match picture_format(bytes) {
        Some(ImageFormat::Png) => (be32(bytes, 16)?, be32(bytes, 20)?),
        Some(ImageFormat::Gif) => (le16(bytes, 6)?, le16(bytes, 8)?),
        Some(ImageFormat::Bmp) => bmp_dimensions(bytes)?,
        Some(ImageFormat::Jpeg) => jpeg_frame_dimensions(bytes)?,
        Some(ImageFormat::Webp) => webp_canvas_dimensions(bytes)?,
        Some(_) => return None,
        None => svg_size(bytes)?,
    };
    (size.0 > 0 && size.1 > 0).then_some(size)
}

// usvg's `Options::default()`, which the app sizes and draws an SVG with.
const DEFAULT_SIDE: f64 = 100.;
const DEFAULT_FONT_SIZE: f64 = 12.;

// An SVG's size as usvg sizes it: its root's width and height, a missing or
// unreadable side as 100%; an absolute unit or em and ex of the root's font
// size as they say, a percentage of its viewBox's side, else of usvg's default
// side. `None` where the first element is no `<svg>`, or a side is under a pixel.
pub fn svg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let tag = svg_root(bytes)?;
    let view_box = attribute(tag, "viewBox").and_then(view_box);
    let font = match attribute(tag, "font-size").map(|size| length(size, DEFAULT_FONT_SIZE)) {
        Some(Length::Absolute(size)) => size,
        Some(Length::Percent(share)) => DEFAULT_FONT_SIZE * share / 100.,
        None => DEFAULT_FONT_SIZE,
    };
    let side = |name, of_box: Option<f64>| {
        let read = attribute(tag, name).map(|value| length(value, font));
        match read.unwrap_or(Length::Percent(100.)) {
            Length::Absolute(pixels) => pixels,
            Length::Percent(share) => of_box.unwrap_or(DEFAULT_SIDE) * share / 100.,
        }
    };
    let width = side("width", view_box.map(|(width, _)| width));
    let height = side("height", view_box.map(|(_, height)| height));
    let pixels = |side: f64| {
        let side = side.round();
        (1. ..=f64::from(u32::MAX))
            .contains(&side)
            .then_some(side as u32)
    };
    Some((pixels(width)?, pixels(height)?))
}

enum Length {
    Absolute(f64),
    Percent(f64),
}

fn length(value: &str, font: f64) -> Length {
    let value = value.trim();
    let (number, unit) = value.split_at(number_end(value));
    let Ok(number) = number.parse::<f64>() else {
        return Length::Percent(100.);
    };
    let per_unit = match unit {
        "" | "px" => 1.,
        "pt" => 4. / 3.,
        "pc" => 16.,
        "in" => 96.,
        "cm" => 96. / 2.54,
        "mm" => 96. / 25.4,
        "em" => font,
        "ex" => font / 2.,
        "%" => return Length::Percent(number),
        _ => return Length::Percent(100.),
    };
    Length::Absolute(number * per_unit)
}

fn number_end(value: &str) -> usize {
    let bytes = value.as_bytes();
    let digits = |from: usize| {
        let run = bytes.get(from..).unwrap_or_default();
        from + run.iter().take_while(|byte| byte.is_ascii_digit()).count()
    };
    let mut end = digits(usize::from(matches!(bytes.first(), Some(b'+' | b'-'))));
    if bytes.get(end) == Some(&b'.') {
        end = digits(end + 1);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let signed = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let exponent = digits(signed);
        if exponent > signed {
            end = exponent;
        }
    }
    end
}

fn view_box(value: &str) -> Option<(f64, f64)> {
    let numbers: Vec<f64> = value
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|number| !number.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    match numbers[..] {
        [_, _, width, height] if width > 0. && height > 0. => Some((width, height)),
        _ => None,
    }
}

fn svg_root(bytes: &[u8]) -> Option<&str> {
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(cut) => std::str::from_utf8(&bytes[..cut.valid_up_to()]).ok()?,
    };
    let mut rest = text.strip_prefix('\u{feff}').unwrap_or(text);
    loop {
        rest = rest.trim_start();
        rest = match () {
            _ if rest.starts_with("<?") => rest.split_once("?>")?.1,
            _ if rest.starts_with("<!--") => rest.split_once("-->")?.1,
            _ if rest.starts_with("<!DOCTYPE") => after_doctype(rest)?,
            _ => break,
        };
    }
    let tag = rest.strip_prefix("<svg")?;
    let tag = &tag[..tag_end(tag)?];
    let named_svg =
        tag.is_empty() || tag.starts_with(|c: char| c.is_ascii_whitespace() || c == '/');
    named_svg.then_some(tag)
}

fn after_doctype(rest: &str) -> Option<&str> {
    let open = rest.find(['[', '>'])?;
    let end = match rest[open..].starts_with('[') {
        true => open + rest[open..].find(']')?,
        false => open,
    };
    let close = end + rest[end..].find('>')?;
    Some(&rest[close + 1..])
}

fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (at, c) in tag.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), _) if c == open => quote = None,
            (None, '>') => return Some(at),
            _ => {}
        }
    }
    None
}

fn attribute<'a>(tag: &'a str, wanted: &str) -> Option<&'a str> {
    let mut rest = tag;
    loop {
        let (name, after) = rest.split_once('=')?;
        let after = after.trim_start();
        let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (value, next) = after[1..].split_once(quote)?;
        if name.trim_matches(|c: char| c.is_ascii_whitespace() || c == '/') == wanted {
            return Some(value);
        }
        rest = next;
    }
}

// The size a picture of `natural` size draws at in `room`: its own where it
// fits, else scaled down until it does, its aspect kept. Never past 1:1.
pub fn fit(natural: (u32, u32), room: (f32, f32)) -> (f32, f32) {
    let (width, height) = (natural.0 as f32, natural.1 as f32);
    let (room_w, room_h) = (room.0.max(0.), room.1.max(0.));
    if width <= room_w && height <= room_h {
        return (width, height);
    }
    match width * room_h >= height * room_w {
        true => (room_w, height * room_w / width),
        false => (width * room_h / height, room_h),
    }
}

pub fn in_its_shape(picture: Img, (width, height): (f32, f32)) -> Div {
    let picture = picture.w(px(width)).max_w_full();
    div().child(picture.aspect_ratio(width / height))
}

fn be16(bytes: &[u8], at: usize) -> Option<u32> {
    let pair = bytes.get(at..at + 2)?;
    Some(u16::from_be_bytes([pair[0], pair[1]]).into())
}

fn le16(bytes: &[u8], at: usize) -> Option<u32> {
    let pair = bytes.get(at..at + 2)?;
    Some(u16::from_le_bytes([pair[0], pair[1]]).into())
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn le24(bytes: &[u8], at: usize) -> Option<u32> {
    let three = bytes.get(at..at + 3)?;
    Some(u32::from_le_bytes([three[0], three[1], three[2], 0]))
}

fn bmp_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    match le32(bytes, 14)? {
        12 => Some((le16(bytes, 18)?, le16(bytes, 20)?)),
        _ => {
            let width = le32(bytes, 18)? as i32;
            let height = le32(bytes, 22)? as i32;
            Some((width.unsigned_abs(), height.unsigned_abs()))
        }
    }
}

fn jpeg_frame_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    let mut on_its_side = false;
    loop {
        if *bytes.get(at)? != 0xff {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        match marker {
            0xff => at += 1,
            0x01 | 0xd0..=0xd7 => at += 2,
            0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => {
                let (width, height) = (be16(bytes, at + 7)?, be16(bytes, at + 5)?);
                return Some(match on_its_side {
                    true => (height, width),
                    false => (width, height),
                });
            }
            _ => {
                let next = at + 2 + usize::try_from(be16(bytes, at + 2)?).ok()?;
                let exif = (marker == 0xe1).then(|| bytes.get(at + 4..next)).flatten();
                if let Some(turn) = exif.and_then(exif_orientation) {
                    on_its_side = matches!(turn, 5..=8);
                }
                at = next;
            }
        }
    }
}

fn exif_orientation(segment: &[u8]) -> Option<u32> {
    type Read = fn(&[u8], usize) -> Option<u32>;
    const ORIENTATION: u32 = 0x0112;
    let tiff = segment.strip_prefix(b"Exif\0\0")?;
    let (half, word): (Read, Read) = match tiff.get(..4)? {
        b"II*\0" => (le16, le32),
        b"MM\0*" => (be16, be32),
        _ => return None,
    };
    let fields = tiff.get(usize::try_from(word(tiff, 4)?).ok()?..)?;
    let count = usize::try_from(half(fields, 0)?).ok()?;
    (0..count)
        .map(|nth| 2 + nth * 12)
        .find(|field| half(fields, *field) == Some(ORIENTATION))
        .and_then(|field| half(fields, field + 8))
}

fn webp_canvas_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    match bytes.get(12..16)? {
        b"VP8 " if bytes.get(23..26)? == [0x9d, 0x01, 0x2a] => {
            Some((le16(bytes, 26)? & 0x3fff, le16(bytes, 28)? & 0x3fff))
        }
        b"VP8L" if *bytes.get(20)? == 0x2f => {
            let bits = le32(bytes, 21)?;
            Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
        }
        b"VP8X" => Some((le24(bytes, 24)? + 1, le24(bytes, 27)? + 1)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "laid")]
    #[test]
    fn a_picture_in_its_shape_is_as_tall_as_the_width_it_gets_makes_it() {
        use crate::InteractiveElement;

        for (column, (wide, high)) in [(250., (250., 125.)), (500., (360., 180.))] {
            let picture = in_its_shape(crate::blob_img(Vec::new()), (360., 180.));
            let drawn = div().w_full().flex().flex_col().child(picture.id("box"));
            let (node, styles, _) = crate::testing::lower(|_: &mut crate::Context<()>| drawn);
            let laid = crate::testing::laid::laid(&node, &styles, column);
            let [picture] = laid.pictures()[..] else {
                panic!("one picture");
            };
            assert_eq!((picture.width(), picture.height()), (wide, high));
            assert_eq!(laid.place("box").expect("its box").height(), high);
        }
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        bytes.extend(13u32.to_be_bytes());
        bytes.extend(b"IHDR");
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        bytes
    }

    fn riff(chunk: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut bytes = b"RIFF\0\0\0\0WEBP".to_vec();
        bytes.extend(chunk);
        bytes.extend((body.len() as u32).to_le_bytes());
        bytes.extend(body);
        bytes
    }

    #[test]
    fn each_format_says_its_size_from_its_header() {
        assert_eq!(picture_size(&png(640, 480)), Some((640, 480)));
        let screen: [u8; 7] = [0x80, 0x02, 0xe0, 0x01, 0, 0, 0];
        let gif = [b"GIF89a".as_slice(), &screen].concat();
        assert_eq!(picture_size(&gif), Some((640, 480)));
        let mut bmp = b"BM\0\0\0\0\0\0\0\0\0\0\0\0".to_vec();
        bmp.extend(40u32.to_le_bytes());
        bmp.extend(640i32.to_le_bytes());
        bmp.extend((-480i32).to_le_bytes());
        assert_eq!(picture_size(&bmp), Some((640, 480)));
        let start: [u8; 2] = [0xff, 0xd8];
        let app0: [u8; 6] = [0xff, 0xe0, 0x00, 0x04, 0x00, 0x00];
        let frame: [u8; 10] = [0xff, 0xc2, 0x00, 0x11, 0x08, 0x01, 0xe0, 0x02, 0x80, 0x03];
        let jpeg = [start.as_slice(), &app0, &frame].concat();
        assert_eq!(picture_size(&jpeg), Some((640, 480)));
        let lossy: [u8; 10] = [0, 0, 0, 0x9d, 0x01, 0x2a, 0x80, 0x02, 0xe0, 0x01];
        assert_eq!(picture_size(&riff(b"VP8 ", &lossy)), Some((640, 480)));
        let sides: u32 = 639 | (479 << 14);
        let lossless = [[0x2f_u8].as_slice(), &sides.to_le_bytes()].concat();
        assert_eq!(picture_size(&riff(b"VP8L", &lossless)), Some((640, 480)));
        let canvas: [u8; 10] = [0, 0, 0, 0, 0x7f, 0x02, 0x00, 0xdf, 0x01, 0x00];
        assert_eq!(picture_size(&riff(b"VP8X", &canvas)), Some((640, 480)));
    }

    #[test]
    fn a_photo_written_on_its_side_has_the_size_it_is_drawn_at() {
        let photo = |tiff: &[u8]| {
            let exif = [b"Exif\0\0", tiff].concat();
            let length = (exif.len() as u16 + 2).to_be_bytes();
            let frame: [u8; 10] = [0xff, 0xc0, 0x00, 0x11, 0x08, 0x01, 0xe0, 0x02, 0x80, 0x03];
            let start: [u8; 4] = [0xff, 0xd8, 0xff, 0xe1];
            [start.as_slice(), &length, &exif, &frame].concat()
        };
        let little = |turn: u8| {
            let make: [u8; 12] = [0x0f, 1, 2, 0, 4, 0, 0, 0, b'a', b'b', b'c', 0];
            let orientation: [u8; 12] = [0x12, 1, 3, 0, 1, 0, 0, 0, turn, 0, 0, 0];
            photo(&[b"II*\0\x08\0\0\0\x02\0".as_slice(), &make, &orientation].concat())
        };
        let big = |turn: u8| {
            let orientation: [u8; 12] = [1, 0x12, 0, 3, 0, 0, 0, 1, 0, turn, 0, 0];
            photo(&[b"MM\0*\0\0\0\x08\0\x01".as_slice(), &orientation].concat())
        };
        for turn in 1..=4 {
            assert_eq!(picture_size(&little(turn)), Some((640, 480)), "{turn}");
            assert_eq!(picture_size(&big(turn)), Some((640, 480)), "{turn}");
        }
        for turn in 5..=8 {
            assert_eq!(picture_size(&little(turn)), Some((480, 640)), "{turn}");
            assert_eq!(picture_size(&big(turn)), Some((480, 640)), "{turn}");
        }
        for untold in [b"II*\0\xff\0\0\0".as_slice(), b"II*\0", b"XX"] {
            assert_eq!(picture_size(&photo(untold)), Some((640, 480)));
        }
    }

    #[test]
    fn a_header_cut_short_or_naming_no_size_has_none() {
        assert_eq!(picture_size(&png(640, 480)[..20]), None);
        assert_eq!(picture_size(&png(0, 480)), None);
        assert_eq!(picture_size(&[0xff, 0xd8, 0xff, 0xd9]), None);
    }

    #[test]
    fn an_svg_is_sized_as_usvg_sizes_it() {
        let size = |svg: &str| svg_size(svg.as_bytes());
        assert_eq!(size(r#"<svg width="640" height="480"/>"#), Some((640, 480)));
        assert_eq!(size(r#"<svg width="64px" height="1in">"#), Some((64, 96)));
        assert_eq!(
            size(r#"<svg width="30pt" height="2.54cm">"#),
            Some((40, 96))
        );
        let mermaid =
            r#"<svg width="100%" viewBox="0 0 320 180" xmlns="http://www.w3.org/2000/svg">"#;
        assert_eq!(size(mermaid), Some((320, 180)));
        assert_eq!(
            size(r#"<svg width="50%" viewBox="0,0,320,180">"#),
            Some((160, 180))
        );
        assert_eq!(
            size(r#"<svg width="10em" height="2em" viewBox="0 0 30 20">"#),
            Some((120, 24))
        );
        assert_eq!(
            size(r#"<svg font-size="20" width="2em" height="1ex">"#),
            Some((40, 10))
        );
        assert_eq!(size(r#"<svg width="1e2" height="5E1">"#), Some((100, 50)));
        let unsized_svg = r#"<svg xmlns="http://www.w3.org/2000/svg">"#;
        assert_eq!(size(unsized_svg), Some((100, 100)), "usvg's default side");
        assert_eq!(size(r#"<svg width="640"/>"#), Some((640, 100)));
        assert_eq!(size(r#"<svg width="50%" height="wide">"#), Some((50, 100)));
        let declared = "\u{feff}<?xml version=\"1.0\"?>\n<!-- drawn > by hand -->\n<!DOCTYPE svg [ <!ENTITY a \">\"> ]>\n<svg title='a > b' viewBox=\"0 0 12 8\">";
        assert_eq!(size(declared), Some((12, 8)));
        assert_eq!(format_of(declared.as_bytes()), Some(ImageFormat::Svg));
        assert_eq!(picture_size(declared.as_bytes()), Some((12, 8)));
    }

    #[test]
    fn bytes_that_are_no_svg_or_name_no_size_have_none() {
        let size = |svg: &str| svg_size(svg.as_bytes());
        assert_eq!(size(r#"<svg width="0" height="10">"#), None);
        assert_eq!(size(r#"<svg width="0.4" height="10">"#), None);
        assert_eq!(size(r#"<html><svg width="10" height="10">"#), None);
        assert_eq!(size(r#"<svgx width="10" height="10">"#), None);
        assert_eq!(size(r#"<svg width="10" height="10""#), None);
        assert_eq!(size("plain words"), None);
        assert_eq!(format_of(b"plain words"), None);
        assert_eq!(picture_format(br#"<svg width="1" height="1"/>"#), None);
    }

    #[test]
    fn a_picture_fits_its_room_keeping_its_aspect_and_never_grows() {
        assert_eq!(fit((96, 96), (360., 240.)), (96., 96.));
        assert_eq!(fit((4000, 1000), (360., 240.)), (360., 90.));
        assert_eq!(fit((1000, 4000), (360., 240.)), (60., 240.));
        assert_eq!(fit((4000, 3000), (800., 600.)), (800., 600.));
        assert_eq!(fit((360, 240), (360., 240.)), (360., 240.));
        assert_eq!(fit((10, 10), (-5., 240.)), (0., 0.));
    }
}
