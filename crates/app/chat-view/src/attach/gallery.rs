//! A message's image selection and completed horizontal pan.
use crate::{Chat, attach::Enlarged};
use chat::message::Attachment;
use view::prelude::*;
use view::wire::interactivity::TouchPhase;

#[derive(Clone)]
pub(crate) struct Gallery {
    pub(crate) files: Vec<Attachment>,
    pub(crate) selected: usize,
    pan: Option<(f32, f32)>,
}

#[derive(Clone, Copy)]
pub(crate) enum Step {
    Previous,
    Next,
}

impl Gallery {
    pub(crate) fn file(&self) -> &Attachment {
        &self.files[self.selected]
    }

    pub(crate) fn can_step(&self, step: Step) -> bool {
        match step {
            Step::Previous => self.selected > 0,
            Step::Next => self.selected + 1 < self.files.len(),
        }
    }

    fn panned(&mut self, event: &ScrollWheelEvent) -> Option<Step> {
        let delta = event.delta.pixel_delta(px(1.));
        let (x, y) = (f32::from(delta.x), f32::from(delta.y));
        match TouchPhase::from(event.touch_phase) {
            TouchPhase::Started => {
                self.pan = Some((x, y));
                None
            }
            TouchPhase::Moved => {
                if let Some(pan) = self.pan.as_mut() {
                    pan.0 += x;
                    pan.1 += y;
                }
                None
            }
            TouchPhase::Cancelled => {
                self.pan = None;
                None
            }
            TouchPhase::Ended => {
                let (dx, dy) = self.pan.take()?;
                let (dx, dy) = (dx + x, dy + y);
                (dx.abs() > dy.abs()).then_some(if dx < 0. { Step::Next } else { Step::Previous })
            }
        }
    }
}

impl Chat {
    pub(crate) fn open_gallery(
        &mut self,
        files: Vec<Attachment>,
        selected: usize,
        cx: &mut Context<Self>,
    ) {
        if selected >= files.len() {
            return;
        }
        self.enlarged = Some(Enlarged::Gallery(Gallery {
            files,
            selected,
            pan: None,
        }));
        cx.notify();
    }

    pub(crate) fn gallery_step(&mut self, step: Step, cx: &mut Context<Self>) {
        let Some(Enlarged::Gallery(gallery)) = self.enlarged.as_mut() else {
            return;
        };
        if !gallery.can_step(step) {
            return;
        }
        gallery.selected = match step {
            Step::Previous => gallery.selected - 1,
            Step::Next => gallery.selected + 1,
        };
        cx.notify();
    }

    pub(crate) fn gallery_pan(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let Some(Enlarged::Gallery(gallery)) = self.enlarged.as_mut() else {
            return;
        };
        if let Some(step) = gallery.panned(event) {
            self.gallery_step(step, cx);
        }
    }
}
