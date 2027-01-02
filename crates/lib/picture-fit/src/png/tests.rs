use image::metadata::Orientation;
use model_wire::picture::Format;
use png::{BitDepth, ColorType, Compression, Encoder, Filter};

use super::paeth;
use crate::rows::whole;
use crate::{Seen, looked_at};

const SIDE: (u32, u32) = (173, 61);

const FILTERS: [Filter; 6] = [
    Filter::NoFilter,
    Filter::Sub,
    Filter::Up,
    Filter::Avg,
    Filter::Paeth,
    Filter::Adaptive,
];

const KINDS: [(ColorType, BitDepth); 15] = [
    (ColorType::Grayscale, BitDepth::One),
    (ColorType::Grayscale, BitDepth::Two),
    (ColorType::Grayscale, BitDepth::Four),
    (ColorType::Grayscale, BitDepth::Eight),
    (ColorType::Grayscale, BitDepth::Sixteen),
    (ColorType::Indexed, BitDepth::One),
    (ColorType::Indexed, BitDepth::Two),
    (ColorType::Indexed, BitDepth::Four),
    (ColorType::Indexed, BitDepth::Eight),
    (ColorType::GrayscaleAlpha, BitDepth::Eight),
    (ColorType::GrayscaleAlpha, BitDepth::Sixteen),
    (ColorType::Rgb, BitDepth::Eight),
    (ColorType::Rgb, BitDepth::Sixteen),
    (ColorType::Rgba, BitDepth::Eight),
    (ColorType::Rgba, BitDepth::Sixteen),
];

struct Made {
    side: (u32, u32),
    kind: ColorType,
    bits: BitDepth,
    filter: Filter,
    compression: Compression,
    exif: Option<Vec<u8>>,
}

impl Made {
    fn of(kind: ColorType, bits: BitDepth) -> Made {
        Made {
            side: SIDE,
            kind,
            bits,
            filter: Filter::Adaptive,
            compression: Compression::Balanced,
            exif: None,
        }
    }

    fn as_a_file_of_flat_bands_slopes_and_noise(&self) -> Vec<u8> {
        let (width, height) = self.side;
        let mut file = Vec::new();
        let mut encoder = Encoder::new(&mut file, width, height);
        encoder.set_color(self.kind);
        encoder.set_depth(self.bits);
        encoder.set_compression(self.compression);
        encoder.set_filter(self.filter);
        if self.kind == ColorType::Indexed {
            let colours = 1 << self.bits as usize;
            let list = (0..colours * 3).map(|at| (at * 37 % 256) as u8);
            encoder.set_palette(list.collect::<Vec<u8>>());
            encoder.set_trns(
                (0..colours / 2)
                    .map(|at| (at * 91) as u8)
                    .collect::<Vec<u8>>(),
            );
        }
        let mut writer = encoder.write_header().unwrap();
        if let Some(exif) = &self.exif {
            writer.write_chunk(png::chunk::eXIf, exif).unwrap();
        }
        let size = width as usize * self.kind.samples() * self.bits as usize;
        let size = size.div_ceil(8);
        let mut dice = 1u32;
        let bytes = (0..height as usize).flat_map(|row| (0..size).map(move |at| (row, at)));
        let bytes = bytes.map(|(row, at)| {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            match row % 24 {
                0..8 => 255,
                8..16 => (at / 4 * 3 + row * 5) as u8,
                16..20 => (dice >> 24) as u8,
                _ => (dice >> 24 & dice >> 16 & dice >> 8) as u8,
            }
        });
        writer
            .write_image_data(&bytes.collect::<Vec<u8>>())
            .unwrap();
        writer.finish().unwrap();
        file
    }
}

fn read(file: &[u8], side: (u32, u32)) -> Option<Seen> {
    super::read(file, side, looked_at(side))
}

fn samples(seen: &Seen) -> Vec<Vec<u8>> {
    let (width, height) = looked_at(seen.side);
    let (width, height) = match seen.orientation.to_exif() > 4 {
        true => (height, width),
        false => (width, height),
    };
    let side = (width as usize, height as usize);
    let planes = seen.planes.planes.iter();
    planes.map(|plane| plane.samples(side)).collect()
}

fn assert_read_as_by_the_image_crate(file: &[u8], side: (u32, u32), most_apart: u8, made: &str) {
    let seen = read(file, side).unwrap_or_else(|| panic!("{made}: it would be read whole"));
    let other = whole(file, Format::Png).unwrap();
    assert_eq!(seen.side, other.side, "{made}");
    assert_eq!(seen.is_seen_through, other.is_seen_through, "{made}");
    let (seen, other) = (samples(&seen), samples(&other));
    assert_eq!(seen.len(), other.len(), "{made}");
    for (plane, other) in seen.iter().zip(&other) {
        let apart = plane.iter().zip(other).map(|(one, two)| one.abs_diff(*two));
        assert!(apart.max().unwrap() <= most_apart, "{made}");
    }
}

#[test]
fn a_png_of_any_making_is_read_as_any_reader_reads_it() {
    let compressions = [
        Compression::NoCompression,
        Compression::Fastest,
        Compression::High,
    ];
    for (kind, bits) in KINDS {
        for filter in FILTERS {
            for compression in compressions {
                let made = Made {
                    filter,
                    compression,
                    ..Made::of(kind, bits)
                };
                let most_apart_as_one_cuts_and_one_rounds = match bits {
                    BitDepth::Sixteen => 2,
                    _ => 0,
                };
                let words = format!("{kind:?}, {bits:?}, {filter:?}, {compression:?}");
                assert_read_as_by_the_image_crate(
                    &made.as_a_file_of_flat_bands_slopes_and_noise(),
                    SIDE,
                    most_apart_as_one_cuts_and_one_rounds,
                    &words,
                );
            }
        }
    }
}

#[test]
fn a_png_of_any_size_is_read_to_its_last_pixel() {
    for side in [(1, 1), (1, 300), (7, 3), (1568, 5), (1569, 40), (4000, 700)] {
        let made = Made {
            side,
            ..Made::of(ColorType::Rgb, BitDepth::Eight)
        };
        assert_read_as_by_the_image_crate(
            &made.as_a_file_of_flat_bands_slopes_and_noise(),
            side,
            0,
            &format!("{side:?}"),
        );
    }
}

#[test]
fn a_png_is_turned_as_its_exif_says() {
    for turn in 1..=8 {
        let exif = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let mut exif = exif.to_vec();
        exif[19] = turn;
        let made = Made {
            exif: Some(exif),
            ..Made::of(ColorType::Rgb, BitDepth::Eight)
        };
        let file = made.as_a_file_of_flat_bands_slopes_and_noise();
        let seen = read(&file, SIDE).unwrap();
        assert_eq!(seen.orientation, Orientation::from_exif(turn).unwrap());
        let mut stored = image::load_from_memory(&file).unwrap();
        stored.apply_orientation(seen.orientation);
        let stored = stored.to_rgb8();
        for (channel, plane) in samples(&seen).iter().enumerate() {
            let shown = stored.pixels().map(|pixel| pixel.0[channel]);
            assert!(shown.eq(plane.iter().copied()), "{turn}, {channel}");
        }
    }
}

#[test]
fn a_png_cut_short_or_of_other_sides_is_not_read() {
    let file =
        Made::of(ColorType::Rgba, BitDepth::Eight).as_a_file_of_flat_bands_slopes_and_noise();
    assert!(read(&file, SIDE).is_some());
    assert!(read(&file, (SIDE.0, SIDE.1 + 1)).is_none());
    for at in (0..file.len() - 40).step_by(97) {
        assert!(read(&file[..at], SIDE).is_none(), "{at}");
    }
}

fn paeth_as_its_specification_says([left, above, above_left]: [i32; 3]) -> i32 {
    let led_to = left + above - above_left;
    let nearest = [left, above, above_left].into_iter();
    nearest.min_by_key(|one| (led_to - one).abs()).unwrap()
}

#[test]
fn paeth_is_right_for_every_colour_beside_every_other() {
    for left in 0..256 {
        for above in 0..256 {
            for above_left in 0..64 {
                let colours = [(0, 0), (64, 255), (128, 90), (192, 165)]
                    .map(|(from, turned)| [left ^ turned, above ^ turned, from + above_left]);
                let pixel = |which: usize| {
                    let colours = colours.iter().rev();
                    colours.fold(0, |pixel, colour| pixel << 16 | colour[which] as u64)
                };
                let made = paeth(pixel(0), pixel(1), pixel(2)).to_le_bytes();
                let made = [made[0], made[2], made[4], made[6]].map(i32::from);
                let said = colours.map(paeth_as_its_specification_says);
                assert_eq!(made, said, "{colours:?}");
            }
        }
    }
}
