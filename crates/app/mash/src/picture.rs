//! A picture as mash reads and writes it: any png, jpeg, webp or gif comes in as light, and goes out
//! between one ground and one ink, print as a png of a few shades and a photograph as a jpeg.
use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageError, ImageReader};
use program::{Error, invalid};

const LONG_SIDE: u32 = 1600;
const JPEG_QUALITY: u8 = 85;

const GROUND: [u8; 3] = [0x11, 0x11, 0x11];
const INK: [u8; 3] = [0xF9, 0xF8, 0xF5];

const DEEPEST: u32 = 15;

/// How light each point of a picture is, 0 to 1, row by row.
pub(crate) struct Light {
    pub(crate) wide: usize,
    pub(crate) high: usize,
    pub(crate) points: Vec<f32>,
}

pub(crate) fn opened(path: &str, file: &[u8]) -> Result<DynamicImage, Error> {
    let unread = |error: ImageError| invalid(format!("{path} does not read as a picture: {error}"));
    let reader = ImageReader::new(Cursor::new(file)).with_guessed_format();
    let reader = reader.map_err(|error| unread(error.into()))?;
    let mut decoder = reader.into_decoder().map_err(unread)?;
    let turned = decoder.orientation().map_err(unread)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(unread)?;
    picture.apply_orientation(turned);
    Ok(picture)
}

pub(crate) fn even_sides_of_its_own_shape(picture: &DynamicImage) -> [u32; 2] {
    let own = [picture.width(), picture.height()];
    let longer = own[0].max(own[1]).max(1);
    own.map(|side| {
        let halves = f64::from(side) * f64::from(LONG_SIDE) / f64::from(longer) / 2.;
        (halves.round() as u32).max(1) * 2
    })
}

pub(crate) fn light(picture: &DynamicImage, [wide, high]: [u32; 2]) -> Light {
    let laid = picture
        .resize_exact(wide, high, FilterType::Triangle)
        .to_rgba32f();
    let points = laid.pixels().map(|point| {
        let [red, green, blue, cover] = point.0;
        (0.299 * red + 0.587 * green + 0.114 * blue) * cover
    });
    Light {
        wide: wide as usize,
        high: high as usize,
        points: points.collect(),
    }
}

fn coloured(shade: u32, of: u32) -> [u8; 3] {
    [0, 1, 2].map(|channel| {
        let (from, to) = (u32::from(GROUND[channel]), u32::from(INK[channel]));
        ((from * of + (to - from) * shade + of / 2) / of) as u8
    })
}

fn palette() -> Vec<u8> {
    (0..=DEEPEST)
        .flat_map(|shade| coloured(shade, DEEPEST))
        .collect()
}

fn unwritten(error: impl std::fmt::Display) -> Error {
    invalid(format!("the picture could not be written: {error}"))
}

pub(crate) fn png(ink: &[u8], [wide, high]: [u32; 2]) -> Result<Vec<u8>, Error> {
    let shade = |ink: u8| ((u32::from(ink) * DEEPEST + 127) / 255) as u8;
    let pairs = ink.chunks_exact(2);
    let points: Vec<u8> = pairs
        .map(|pair| shade(pair[0]) << 4 | shade(pair[1]))
        .collect();
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, wide, high);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Four);
    encoder.set_palette(palette());
    encoder.set_filter(png::Filter::NoFilter);
    let mut writer = encoder.write_header().map_err(unwritten)?;
    writer.write_image_data(&points).map_err(unwritten)?;
    writer.finish().map_err(unwritten)?;
    Ok(file)
}

pub(crate) fn jpeg(light: &Light, exposure: f32) -> Result<Vec<u8>, Error> {
    let shades = (light.points.iter()).map(|point| (point * exposure * 255.).round() as u8);
    let points: Vec<u8> = shades
        .flat_map(|shade| coloured(u32::from(shade), 255))
        .collect();
    let (wide, high) = (light.wide as u32, light.high as u32);
    let mut file = Vec::new();
    JpegEncoder::new_with_quality(&mut file, JPEG_QUALITY)
        .encode(&points, wide, high, ExtendedColorType::Rgb8)
        .map_err(unwritten)?;
    Ok(file)
}
