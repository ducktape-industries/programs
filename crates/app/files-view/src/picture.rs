//! How wide an open picture is drawn: as wide as it is, or as the room its page has where that is
//! less, times what its reader zoomed it by. The next page starts over.
use view::prelude::*;

use crate::Files;

const LEAST: f32 = 0.25;
const MOST: f32 = 4.;

/// The room a picture's page gives it, heard as it is laid out, and what its reader zoomed it by.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Zoomed {
    room: f32,
    by: f32,
}

impl Default for Zoomed {
    fn default() -> Self {
        Self { room: 1., by: 1. }
    }
}

impl Zoomed {
    pub(crate) fn heard_room(&mut self, room: f32) -> bool {
        let was = std::mem::replace(&mut self.room, room.max(1.));
        was != self.room
    }

    pub(crate) fn starts_over(&mut self) {
        self.by = 1.;
    }

    pub(crate) fn own_width(&self, picture: &Image) -> f32 {
        let size = view::picture::picture_size(picture.bytes());
        size.map_or(self.room, |(width, _)| width as f32)
    }

    pub(crate) fn drawn(&self, own: f32) -> f32 {
        self.fitted(own) * self.by
    }

    pub(crate) fn grows(&self, own: f32) -> bool {
        self.by < self.most(own)
    }

    pub(crate) fn shrinks(&self) -> bool {
        self.by > LEAST
    }

    pub(crate) fn is_fitted(&self) -> bool {
        (self.by - 1.).abs() < 0.01
    }

    fn fitted(&self, own: f32) -> f32 {
        own.min(self.room)
    }

    fn most(&self, own: f32) -> f32 {
        (own / self.fitted(own)).max(MOST)
    }
}

impl Files {
    pub(crate) fn zoom_picture(&mut self, own: f32, by: f32, cx: &mut Context<Self>) {
        let most = self.picture.most(own);
        self.picture.by = (self.picture.by * by).clamp(LEAST, most);
        cx.notify();
    }

    pub(crate) fn fit_picture(&mut self, cx: &mut Context<Self>) {
        self.picture.starts_over();
        cx.notify();
    }
}
