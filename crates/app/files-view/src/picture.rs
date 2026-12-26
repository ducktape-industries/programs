//! How wide an open picture is drawn: as wide as it is, or as the room its page has where that is
//! less, times what its reader zoomed it by. Until that room is heard the layout holds the picture to
//! it. The next page starts over.
use view::prelude::*;

use crate::Files;

const LEAST: f32 = 0.25;
const MOST: f32 = 4.;

/// The room a picture's page gives it, `None` until it is heard as the page is laid out, and what its
/// reader zoomed it by.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Zoomed {
    room: Option<f32>,
    by: f32,
}

impl Default for Zoomed {
    fn default() -> Self {
        Self { room: None, by: 1. }
    }
}

impl Zoomed {
    pub(crate) fn heard_room(&mut self, room: f32) -> bool {
        let was = self.room.replace(room.max(1.));
        was != self.room
    }

    pub(crate) fn starts_over(&mut self) {
        self.by = 1.;
    }

    pub(crate) fn own_width(&self, picture: &Image) -> Option<f32> {
        let size = view::picture::picture_size(picture.bytes());
        size.map(|(width, _)| width as f32).or(self.room)
    }

    pub(crate) fn drawn(&self, own: Option<f32>) -> Option<f32> {
        Some(own?.min(self.room?) * self.by)
    }

    pub(crate) fn grows(&self, own: Option<f32>) -> bool {
        self.by < self.most(own)
    }

    pub(crate) fn shrinks(&self) -> bool {
        self.by > LEAST
    }

    pub(crate) fn is_fitted(&self) -> bool {
        (self.by - 1.).abs() < 0.01
    }

    fn most(&self, own: Option<f32>) -> f32 {
        let past_its_room = own.zip(self.room).map(|(own, room)| own / own.min(room));
        past_its_room.map_or(MOST, |whole| whole.max(MOST))
    }
}

impl Files {
    pub(crate) fn zoom_picture(&mut self, own: Option<f32>, by: f32, cx: &mut Context<Self>) {
        let most = self.picture.most(own);
        self.picture.by = (self.picture.by * by).clamp(LEAST, most);
        cx.notify();
    }

    pub(crate) fn fit_picture(&mut self, cx: &mut Context<Self>) {
        self.picture.starts_over();
        cx.notify();
    }
}
