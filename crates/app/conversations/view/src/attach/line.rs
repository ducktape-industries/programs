//! How a message's pictures stand in their line: one height for all of them, each as wide as its own
//! shape is there, and the line moved to where one of them begins.
use crate::{Conversation, Pane};
use conversations_contract::message::Attachment;
use view::Point;
use view::prelude::*;

pub(crate) const HIGH: f32 = 180.;
pub(crate) const FILM: f32 = HIGH * 16. / 9.;

#[derive(Clone)]
pub(crate) struct Strip {
    pub(crate) pane: Pane,
    pub(crate) name: String,
    pub(crate) scroll: ScrollHandle,
}

impl Strip {
    pub(crate) fn origin(&self, at: usize) -> String {
        format!("{}/{at}", self.name)
    }
}

const NARROWEST: f32 = HIGH / 3.;
const WIDEST: f32 = HIGH * 4. / 3.;
const UNSHAPED: f32 = HIGH * 3. / 4.;

pub(crate) fn wide(size: Option<(u32, u32)>, playing: bool) -> f32 {
    if playing {
        return FILM;
    }
    match size {
        Some((width, height)) => (HIGH * width as f32 / height as f32).clamp(NARROWEST, WIDEST),
        None => UNSHAPED,
    }
}

impl Conversation {
    pub(crate) fn slide_line(&self, line: &Strip, files: &[Attachment], to: usize) {
        let apart = self.layout.pixels(design::space::XXS);
        let held = self.files();
        let begins: f32 = files
            .iter()
            .take(to)
            .enumerate()
            .map(|(at, file)| {
                let playing = held
                    .started_here(&super::key_of(file), &line.origin(at))
                    .is_some();
                wide(self.drawing(file).map(|drawing| drawing.size), playing) + apart
            })
            .sum();
        line.scroll.set_offset(Point {
            x: px(-begins),
            y: px(0.),
        });
    }
}
