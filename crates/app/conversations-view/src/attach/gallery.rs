//! A message's image selection and completed horizontal pan.
use crate::{
    Conversation,
    attach::{Enlarged, Opening, Unread},
};
use conversations::message::Attachment;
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

impl Conversation {
    pub(crate) fn gallery_ready(&self, files: &[Attachment]) -> bool {
        files.iter().all(|file| {
            let key = (file.path.clone(), file.snapshot);
            let ready = self
                .shown_files
                .get(&key)
                .is_some_and(|shown| shown.chunks.is_some());
            let failed = self.unread_files.get(&key).is_some_and(|(_, state)| {
                matches!(state, Unread::Absent | Unread::Failed | Unread::Refused)
            });
            ready || failed
        })
    }

    pub(crate) fn preview_gallery(
        &mut self,
        files: Vec<Attachment>,
        selected: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = files.get(selected) else {
            return;
        };
        if !self.gallery_ready(&files) {
            return;
        }
        let key = (file.path.clone(), file.snapshot);
        if self
            .opening
            .as_ref()
            .is_some_and(|opening| opening.key == key)
        {
            return;
        }
        let items = files
            .iter()
            .map(|file| SaveFile {
                name: file.name.clone(),
                blobs: self
                    .shown_files
                    .get(&(file.path.clone(), file.snapshot))
                    .and_then(|shown| shown.chunks.clone())
                    .unwrap_or_default(),
            })
            .collect();
        let ask = cx
            .host()
            .ask::<FilePreview>(PreviewFiles::new(items, selected as u32));
        let selected_key = key.clone();
        let task = cx.spawn(async move |this, cx| {
            let answer = ask.await;
            let _ = this.update(cx, |chat, cx| {
                let ours = chat
                    .opening
                    .as_ref()
                    .is_some_and(|opening| opening.key == selected_key);
                if !ours {
                    return;
                }
                chat.opening = None;
                if let Err(refusal) = answer {
                    chat.notice = view::design::sentence(&refusal);
                }
                cx.notify();
            });
        });
        self.opening = Some(Opening {
            key,
            at: self.spot(),
            _asked: task,
        });
        cx.notify();
    }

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
