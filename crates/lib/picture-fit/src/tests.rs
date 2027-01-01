use std::io::Cursor;

use image::metadata::Orientation;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use model_wire::picture::{Format, dimensions};

use super::smaller::Smaller;
use super::{Fitted, LONGEST_SIDE, LONGEST_SIDE_LOOKED_AT, fitted, looked_at};

fn encoded(side: (u32, u32), alpha: u8, format: ImageFormat) -> Vec<u8> {
    let image = RgbaImage::from_fn(side.0, side.1, |x, y| {
        Rgba([
            (x % 251) as u8,
            (y % 241) as u8,
            ((x * y) % 239) as u8,
            alpha,
        ])
    });
    let image = match format {
        ImageFormat::Jpeg => DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(image).to_rgb8()),
        _ => DynamicImage::ImageRgba8(image),
    };
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), format)
        .unwrap();
    bytes
}

// slopes that rise and fall, as a photograph has them more than edges
fn photographed((width, height): (u32, u32)) -> RgbImage {
    let longest = width.max(height);
    let slope = |at: u32| {
        let along = at * 6 * 255 / longest % 510;
        along.min(510 - along) as u8
    };
    RgbImage::from_fn(width, height, |x, y| {
        let (across, down) = (slope(x), slope(y));
        Rgb([across, down, 255 - across / 2])
    })
}

type Making = fn(&mut Encoder<&mut Vec<u8>>);

fn jpeg(image: &RgbImage, making: Making) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = Encoder::new(&mut bytes, 92);
    making(&mut encoder);
    let (width, height) = (image.width() as u16, image.height() as u16);
    encoder
        .encode(image.as_raw(), width, height, ColorType::Rgb)
        .unwrap();
    bytes
}

fn read_as_shown(file: &[u8]) -> Option<super::jpeg::Read> {
    let side = dimensions(file, Format::Jpeg).unwrap();
    super::jpeg::read(file, side, looked_at(side))
}

fn copied(file: &[u8]) -> (Fitted, RgbImage) {
    let fitted = fitted(file).unwrap();
    let copy = fitted.copy.as_ref().unwrap();
    let read = image::load_from_memory(&copy.bytes).unwrap().to_rgb8();
    assert_eq!(read.dimensions(), copy.side);
    (fitted, read)
}

// how far the channels of two pictures are from each other on average
fn apart(one: &RgbImage, other: &RgbImage) -> f64 {
    assert_eq!(one.dimensions(), other.dimensions());
    let channels = one.as_raw().iter().zip(other.as_raw());
    let sum: u64 = channels
        .map(|(one, other)| u64::from(one.abs_diff(*other)))
        .sum();
    sum as f64 / one.as_raw().len() as f64
}

// a picture as large as it is shown, out of every pixel of it
fn smaller(image: &RgbImage) -> RgbImage {
    let of = |(width, height): (u32, u32)| (width as usize, height as usize);
    let to = looked_at(image.dimensions());
    let planes = [0, 1, 2].map(|channel| {
        let mut plane = Smaller::new(of(image.dimensions()), of(to), Orientation::NoTransforms);
        for row in image.rows() {
            let row: Vec<u8> = row.map(|pixel| pixel.0[channel]).collect();
            plane.row(&row);
        }
        plane.made().samples(of(to))
    });
    RgbImage::from_fn(to.0, to.1, |x, y| {
        let at = y as usize * of(to).0 + x as usize;
        Rgb([0, 1, 2].map(|channel| planes[channel][at]))
    })
}

#[test]
fn a_jpeg_of_any_making_and_size_is_copied_as_it_looks() {
    let makings: [(&str, Making); 8] = [
        ("a camera's", |encoder| {
            encoder.set_sampling_factor(SamplingFactor::F_2_2)
        }),
        ("colour whole", |encoder| {
            encoder.set_sampling_factor(SamplingFactor::F_1_1)
        }),
        ("colour half across", |encoder| {
            encoder.set_sampling_factor(SamplingFactor::F_2_1)
        }),
        ("colour half down", |encoder| {
            encoder.set_sampling_factor(SamplingFactor::F_1_2)
        }),
        ("colour a fourth", |encoder| {
            encoder.set_sampling_factor(SamplingFactor::F_4_1)
        }),
        ("in rounds", |encoder| encoder.set_progressive(true)),
        ("with restarts", |encoder| encoder.set_restart_interval(5)),
        ("a channel at a time", |encoder| {
            encoder.set_optimized_huffman_tables(true)
        }),
    ];
    for longest in [1600, 3201, 4205, 6300, 12_600] {
        let image = photographed((longest, 171));
        for (made, making) in makings {
            let file = jpeg(&image, making);
            let is_read_as_shown = read_as_shown(&file).is_some();
            assert!(is_read_as_shown, "{made}: it would be read whole");
            let seen = smaller(&image::load_from_memory(&file).unwrap().to_rgb8());
            let (fitted, copy) = copied(&file);
            assert_eq!(fitted.side, (longest, 171));
            let apart = apart(&copy, &seen);
            println!("{made}, {longest} px: {apart} apart");
            assert!(apart < 3.0);
        }
    }
}

#[test]
fn a_grey_jpeg_is_copied_in_grey() {
    let grey = DynamicImage::ImageRgb8(photographed((3000, 200))).to_luma8();
    let mut file = Vec::new();
    grey.write_to(&mut Cursor::new(&mut file), ImageFormat::Jpeg)
        .unwrap();
    let (_, copy) = copied(&file);
    let seen = smaller(&DynamicImage::ImageLuma8(grey).to_rgb8());
    assert!(apart(&copy, &seen) < 3.0);

    let whole = super::rows::whole(&file, Format::Jpeg).unwrap();
    assert_eq!(whole.planes.planes.len(), 1);
    let copy = super::copy::jpeg(
        &whole.planes,
        (copy.width() as usize, copy.height() as usize),
    );
    let copy = image::load_from_memory(&copy).unwrap().to_rgb8();
    assert!(apart(&copy, &seen) < 3.0);
}

#[test]
fn a_photograph_a_phone_keeps_on_its_side_is_shown_upright() {
    let stored = photographed((2000, 1000));
    let on_its_side: Making = |encoder| {
        let exif = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        encoder.add_exif_metadata(exif).unwrap();
    };
    let (fitted, copy) = copied(&jpeg(&stored, on_its_side));
    assert_eq!(fitted.side, (1000, 2000));
    let seen = smaller(&image::imageops::rotate90(&stored));
    assert!(apart(&copy, &seen) < 3.0);

    let small = photographed((400, 200));
    let (fitted, copy) = copied(&jpeg(&small, on_its_side));
    assert_eq!(fitted.side, (200, 400));
    assert!(apart(&copy, &image::imageops::rotate90(&small)) < 3.0);
}

#[test]
fn a_jpeg_cut_short_is_shown_as_far_as_it_goes() {
    let image = photographed((2000, 1000));
    let file = jpeg(&image, |_| ());
    let (_, copy) = copied(&file[..file.len() / 2]);
    let top = |image: &RgbImage| image::imageops::crop_imm(image, 0, 0, 1568, 300).to_image();
    assert!(apart(&top(&copy), &top(&smaller(&image))) < 3.0);
    assert_eq!(copy.get_pixel(1500, 780).0, [128; 3]);
}

#[test]
fn a_jpeg_of_no_scan_or_of_two_frames_is_not_read_as_shown() {
    let file = jpeg(&photographed((1700, 90)), |_| ());
    let part = |marker: u8| file.windows(2).position(|two| two == [0xFF, marker]);
    let (frame, scan) = (part(0xC0).unwrap(), part(0xDA).unwrap());
    let begins = [&file[..scan], &[0xFF, 0xD9]].concat();
    assert!(read_as_shown(&begins).is_none());
    assert!(fitted(&begins).err().unwrap().contains("could not be read"));
    let twice = [&file[..scan], &file[frame..scan], &file[scan..]].concat();
    assert!(read_as_shown(&twice).is_none());
}

#[test]
fn a_jpeg_is_read_as_shown_by_the_sides_it_was_let_in_by() {
    let file = jpeg(&photographed((1700, 90)), |_| ());
    let at = file.windows(2).position(|two| two == [0xFF, 0xC0]).unwrap();
    let (before, frame) = file.split_at(at);
    let (frame, after) = frame.split_at(19);
    // its own frame stands inside another, and that one in a part of a kind there is none of
    let mut other = frame.to_vec();
    other[3] += frame.len() as u8;
    other[5..9].copy_from_slice(&[0, 180, 13, 72]);
    let hidden = [0xFF, 0x00, 0, 2 + other.len() as u8];
    let file = [before, &hidden, &other, frame, after].concat();
    assert_eq!(dimensions(&file, Format::Jpeg), Some((1700, 90)));
    assert!(super::jpeg::read(&file, (3400, 180), (1568, 83)).is_some());
    assert!(read_as_shown(&file).is_none());
}

#[test]
fn a_small_file_that_says_a_vast_picture_ends_in_words() {
    let gif = |side: u16| {
        let [low, high] = side.to_le_bytes();
        let screen = [low, high, low, high, 0x80, 0, 0, 0, 0, 0, 255, 255, 255];
        let pixel = [0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 1, 0, 0x3B];
        [b"GIF89a".as_slice(), &screen, &pixel].concat()
    };
    assert_eq!(fitted(&gif(1700)).unwrap().side, (1700, 1700));
    let vast = fitted(&gif(LONGEST_SIDE as u16)).err().unwrap();
    assert!(vast.contains("Memory limit exceeded"), "{vast}");
}

#[test]
fn a_broken_file_ends_in_words_or_a_picture() {
    let image = photographed((1700, 90));
    let files = [
        jpeg(&image, |_| ()),
        jpeg(&image, |encoder| encoder.set_progressive(true)),
        jpeg(&image, |encoder| encoder.set_restart_interval(3)),
        encoded((1700, 30), 90, ImageFormat::Png),
    ];
    let mut dice = 1u32;
    for file in files {
        for _ in 0..60 {
            let mut broken = file.clone();
            for _ in 0..3 {
                dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = dice as usize / 7 % broken.len();
                broken[at] = (dice >> 24) as u8;
            }
            let _ = fitted(&broken);
        }
    }
}

#[test]
fn a_screenshot_is_sent_as_a_copy_no_larger_than_the_model_looks_at() {
    let (fitted, _) = copied(&encoded((1179, 2556), 255, ImageFormat::Png));
    assert_eq!((fitted.format, fitted.side), (Format::Png, (1179, 2556)));
    let copy = fitted.copy.unwrap();
    assert_eq!(copy.side.1, LONGEST_SIDE_LOOKED_AT);
    assert!(!copy.transparency_on_white);
    assert_eq!(model_wire::picture::format(&copy.bytes), Some(Format::Jpeg));
}

#[test]
fn a_picture_of_any_other_making_is_copied_as_it_looks() {
    let image = photographed((1900, 300));
    let seen = smaller(&image);
    let image = DynamicImage::ImageRgb8(image);
    let deep = DynamicImage::ImageRgb16(image.to_rgb16());
    let through = DynamicImage::ImageRgba8(image.to_rgba8());
    for (image, format, most) in [
        (&image, ImageFormat::Png, 3.0),
        (&deep, ImageFormat::Png, 3.0),
        (&through, ImageFormat::Png, 3.0),
        (&through, ImageFormat::WebP, 3.0),
        (&through, ImageFormat::Gif, 12.0),
    ] {
        let mut file = Vec::new();
        image.write_to(&mut Cursor::new(&mut file), format).unwrap();
        let (fitted, copy) = copied(&file);
        assert_eq!(fitted.side, (1900, 300));
        let apart = apart(&copy, &seen);
        assert!(apart < most, "{format:?}: {apart} apart");
    }
}

#[test]
fn a_jpeg_the_model_looks_at_whole_goes_as_it_is() {
    let fitted = fitted(&encoded((640, 480), 255, ImageFormat::Jpeg));
    assert!(fitted.unwrap().copy.is_none());
}

#[test]
fn what_shows_through_an_image_is_white_and_said_so() {
    let fitted = fitted(&encoded((1600, 10), 0, ImageFormat::Png));
    let copy = fitted.unwrap().copy.unwrap();
    assert!(copy.told().ends_with("its transparency shown on white"));
    let read = image::load_from_memory(&copy.bytes).unwrap().to_rgb8();
    assert!(
        read.pixels()
            .all(|pixel| pixel.0.iter().all(|channel| *channel > 250))
    );
}

#[test]
fn what_is_no_image_and_what_is_past_any_phone_s_say_why() {
    let refused = |file: &[u8]| fitted(file).err().unwrap();
    assert!(refused(b"a note").contains("not a png"));
    assert!(refused(b"GIF89a\0\0\x01\0\0\0\0;").contains("nothing to show"));
    let longest = encoded((LONGEST_SIDE, 1), 255, ImageFormat::Png);
    assert!(fitted(&longest).unwrap().copy.is_some());
    let longer = encoded((LONGEST_SIDE + 1, 1), 255, ImageFormat::Png);
    assert!(refused(&longer).contains("16384 px on a side"));
}
