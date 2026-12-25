//! How a message's pictures stand in their line: one height for all of them, each as wide as its own
//! shape is there, and the line moved to where one of them begins.
use crate::Conversation;
use crate::attach::files::Files;
use conversations_contract::message::Attachment;
use view::Point;
use view::prelude::*;

pub(crate) const HIGH: f32 = 180.;
const NARROWEST: f32 = HIGH / 3.;
const WIDEST: f32 = HIGH * 4. / 3.;
const UNSHAPED: f32 = HIGH * 3. / 4.;

pub(crate) fn wide(size: Option<(u32, u32)>) -> f32 {
    match size {
        Some((width, height)) => (HIGH * width as f32 / height as f32).clamp(NARROWEST, WIDEST),
        None => UNSHAPED,
    }
}

impl Files {
    pub(crate) fn wide_in_line(&self, file: &Attachment) -> f32 {
        wide(self.picture(file).map(|picture| picture.size))
    }
}

impl Conversation {
    pub(crate) fn slide_line(&self, line: &ScrollHandle, files: &[Attachment], to: usize) {
        let held = self.files();
        let apart = self.layout.pixels(design::space::XXS);
        let begins: f32 = (files.iter().take(to))
            .map(|file| held.wide_in_line(file) + apart)
            .sum();
        line.set_offset(Point {
            x: px(-begins),
            y: px(0.),
        });
    }
}
