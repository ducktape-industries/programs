//! The in-progress mark, three dots lit in turn as a GIF the host plays on its own, and the waiting
//! line that sets it after its words. A view draws either exactly while its own state says work is
//! under way, so nothing of the view's state or logic follows time.
use super::*;
use crate::{Image, ImageFormat, Img, img};
use std::cell::RefCell;
use std::sync::Arc;

pub const IN_PROGRESS_STEP_CENTISECONDS: u16 = 40;
const DOTS: u16 = 3;
const DRAWN_PER_PIXEL: u16 = 4;

type Colours = ([u8; 3], [u8; 3]);

thread_local! {
    static ENCODED: RefCell<Option<(Colours, Arc<Image>)>> = const { RefCell::new(None) };
}

pub fn in_progress(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Img> {
    let colours = (rgb(theme.muted), rgb(theme.faint));
    let picture = ENCODED.with_borrow_mut(|held| {
        let drawn = held
            .as_ref()
            .filter(|(drawn_in, _)| *drawn_in == colours)
            .map(|(_, picture)| picture.clone());
        drawn.unwrap_or_else(|| {
            let bytes = in_progress_gif(colours.0, colours.1);
            let picture = Arc::new(Image::from_bytes(ImageFormat::Gif, bytes));
            *held = Some((colours, picture.clone()));
            picture
        })
    });
    let dot = ::design::spacing::XXS;
    img(picture)
        .w(rem(dot * f64::from(2 * DOTS - 1)))
        .h(rem(dot))
        .flex_none()
        .id(id)
        .role(Role::Image)
        .aria_label(label)
}

pub fn waiting(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let text = text.into();
    quiet(text.clone(), theme)
        .id(id)
        .flex()
        .items_center()
        .gap(space::XS)
        .role(Role::Status)
        .aria_live(gpui::accesskit::Live::Polite)
        .child(in_progress("dots", text, theme))
}

pub fn in_progress_gif(lit: [u8; 3], resting: [u8; 3]) -> Vec<u8> {
    let side = DRAWN_PER_PIXEL * ::design::spacing::XXS as u16;
    let width = side * (2 * DOTS - 1);
    let palette = [[0, 0, 0], lit, resting].concat();
    let mut encoder = gif::Encoder::new(Vec::new(), width, side, &palette)
        .expect("a GIF of a fixed size encodes into memory");
    encoder
        .set_repeat(gif::Repeat::Infinite)
        .expect("a GIF in memory takes its repeat");
    for step in 0..DOTS {
        let buffer: Vec<u8> = (0..side)
            .flat_map(|y| (0..width).map(move |x| pixel(x, y, side, step)))
            .collect();
        let frame = gif::Frame {
            width,
            height: side,
            buffer: buffer.into(),
            delay: IN_PROGRESS_STEP_CENTISECONDS,
            transparent: Some(0),
            dispose: gif::DisposalMethod::Background,
            ..gif::Frame::default()
        };
        encoder
            .write_frame(&frame)
            .expect("a frame of the GIF's own size encodes");
    }
    encoder.into_inner().expect("a GIF in memory finishes")
}

fn pixel(x: u16, y: u16, side: u16, step: u16) -> u8 {
    let cell = x / side;
    let is_dot = cell.is_multiple_of(2);
    let centre = f32::from(side) / 2.;
    let across = f32::from(x % side) + 0.5 - centre;
    let down = f32::from(y) + 0.5 - centre;
    let inside = across * across + down * down <= centre * centre;
    match (is_dot && inside, cell / 2 == step) {
        (false, _) => 0,
        (true, true) => 1,
        (true, false) => 2,
    }
}

fn rgb(colour: Hsla) -> [u8; 3] {
    let gpui::Rgba { r, g, b, .. } = gpui::Rgba::from(colour);
    [r, g, b].map(|channel| (channel.clamp(0., 1.) * 255.).round() as u8)
}
