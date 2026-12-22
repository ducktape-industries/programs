//! One open selection for one attachment or several, and handoff to the device viewer.
use crate::{
    Conversation,
    attach::{Enlarged, Opening, Place, Unread},
};
use conversations_contract::message::Attachment;
use view::prelude::*;
use view::wire::interactivity::TouchPhase;

#[derive(Clone)]
pub(crate) struct Gallery {
    pub(crate) files: Vec<Attachment>,
    pub(crate) selected: usize,
    room: Option<Bounds<Pixels>>,
    detail: Option<Detail>,
    motion: Motion,
}

#[derive(Clone, Copy, PartialEq)]
struct Detail {
    scale: f32,
    dx: f32,
    dy: f32,
}

#[derive(Clone, Copy, Default)]
enum Motion {
    #[default]
    Idle,
    Drag(view::Point<Pixels>),
    Swipe(f32, f32),
}

#[derive(Clone, Copy)]
pub(crate) enum Step {
    Previous,
    Next,
}

#[derive(Clone, Copy)]
pub(crate) enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Select(Step),
    Fit,
    Grow,
    Shrink,
    Arrow(Direction, bool),
    Bounds(Bounds<Pixels>),
    Pinch(view::Point<Pixels>, f32),
    Press(view::Point<Pixels>),
    Drag(view::Point<Pixels>),
    Release,
    Leave,
    Wheel(TouchPhase, f32, f32),
}

pub(crate) struct Draw {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) factor: f32,
}

struct Area {
    w: f32,
    h: f32,
    width: f32,
    height: f32,
    fit: f32,
}

impl Area {
    fn new(bounds: Bounds<Pixels>, (width, height): (u32, u32)) -> Option<Self> {
        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        let width = width as f32;
        let height = height as f32;
        let usable = w > 0. && h > 0. && width > 0. && height > 0.;
        usable.then(|| Self {
            w,
            h,
            width,
            height,
            fit: (w / width).min(h / height).min(1.),
        })
    }

    fn fitted(&self) -> Detail {
        Detail {
            scale: self.fit,
            dx: 0.,
            dy: 0.,
        }
    }

    fn constrain(&self, mut detail: Detail) -> Option<Detail> {
        if detail.scale <= self.fit {
            return None;
        }
        let bound = |offset: f32, side: f32, room: f32| {
            let edge = ((side * detail.scale - room) / 2.).max(0.);
            offset.clamp(-edge, edge)
        };
        detail.dx = bound(detail.dx, self.width, self.w);
        detail.dy = bound(detail.dy, self.height, self.h);
        Some(detail)
    }
}

impl Gallery {
    fn open(files: Vec<Attachment>, selected: usize) -> Self {
        Self {
            files,
            selected,
            room: None,
            detail: None,
            motion: Motion::Idle,
        }
    }

    pub(crate) fn file(&self) -> &Attachment {
        &self.files[self.selected]
    }

    pub(crate) fn can_step(&self, step: Step) -> bool {
        match step {
            Step::Previous => self.selected > 0,
            Step::Next => self.selected + 1 < self.files.len(),
        }
    }

    pub(crate) fn zoomed(&self) -> bool {
        self.detail.is_some()
    }

    pub(crate) fn dragging(&self) -> bool {
        matches!(self.motion, Motion::Drag(_))
    }

    pub(crate) fn draw(&self, size: (u32, u32)) -> Option<Draw> {
        let area = Area::new(self.room?, size)?;
        let detail = self.detail.unwrap_or_else(|| area.fitted());
        let width = area.width * detail.scale;
        let height = area.height * detail.scale;
        Some(Draw {
            left: (area.w - width) / 2. + detail.dx,
            top: (area.h - height) / 2. + detail.dy,
            width,
            height,
            factor: detail.scale / area.fit,
        })
    }

    fn select(&mut self, step: Step) {
        self.motion = Motion::Idle;
        if !self.can_step(step) {
            return;
        }
        self.selected = match step {
            Step::Previous => self.selected - 1,
            Step::Next => self.selected + 1,
        };
        self.detail = None;
    }

    fn wheel(&mut self, phase: TouchPhase, x: f32, y: f32, area: Option<&Area>) {
        if self.dragging() {
            return;
        }
        if matches!(phase, TouchPhase::Cancelled) {
            self.motion = Motion::Idle;
            return;
        }
        if self.zoomed() {
            if let Some(area) = area {
                self.pan(area, x, y);
            }
            return;
        }
        if matches!(phase, TouchPhase::Started) {
            self.motion = Motion::Swipe(x, y);
            return;
        }
        let Motion::Swipe(dx, dy) = self.motion else {
            return;
        };
        let (x, y) = (dx + x, dy + y);
        if matches!(phase, TouchPhase::Moved) {
            self.motion = Motion::Swipe(x, y);
            return;
        }
        self.motion = Motion::Idle;
        if x.abs() > y.abs() {
            self.select(if x < 0. { Step::Next } else { Step::Previous });
        }
    }

    fn pan(&mut self, area: &Area, x: f32, y: f32) {
        let Some(mut detail) = self.detail else {
            return;
        };
        detail.dx += x;
        detail.dy += y;
        self.detail = area.constrain(detail);
    }

    fn zoom(&mut self, area: &Area, by: f32, x: f32, y: f32) {
        let detail = self.detail.unwrap_or_else(|| area.fitted());
        let scale = detail.scale * by;
        let finite =
            (area.width.max(area.height) * scale).is_finite() && (scale / area.fit).is_finite();
        if !finite {
            return;
        }
        self.detail = area.constrain(Detail {
            scale,
            dx: x + (detail.dx - x) * by,
            dy: y + (detail.dy - y) * by,
        });
    }

    fn apply(&mut self, action: Action, size: Option<(u32, u32)>, line: f32) {
        let area = self.room.and_then(|bounds| Area::new(bounds, size?));
        match action {
            Action::Wheel(phase, x, y) => return self.wheel(phase, x, y, area.as_ref()),
            Action::Drag(position) => {
                if let (Motion::Drag(from), Some(area)) = (self.motion, area.as_ref()) {
                    let delta = position - from;
                    self.motion = Motion::Drag(position);
                    self.pan(area, delta.x.into(), delta.y.into());
                }
                return;
            }
            Action::Release if !self.dragging() => return,
            _ => self.motion = Motion::Idle,
        }
        match action {
            Action::Select(step) => self.select(step),
            Action::Bounds(bounds) => {
                self.room = Some(bounds);
                if let Some(area) = size.and_then(|size| Area::new(bounds, size)) {
                    self.detail = self.detail.and_then(|d| area.constrain(d));
                }
            }
            Action::Fit => self.detail = None,
            Action::Arrow(key, repeated) if !self.zoomed() => {
                if !repeated {
                    match key {
                        Direction::Left => self.select(Step::Previous),
                        Direction::Right => self.select(Step::Next),
                        _ => (),
                    }
                }
            }
            _ => {
                let Some(area) = area else {
                    return;
                };
                match action {
                    Action::Grow => self.zoom(&area, 2., 0., 0.),
                    Action::Shrink => self.zoom(&area, 0.5, 0., 0.),
                    Action::Pinch(position, delta) => {
                        let offset = position - self.room.unwrap().origin;
                        let x = f32::from(offset.x) - area.w / 2.;
                        let y = f32::from(offset.y) - area.h / 2.;
                        self.zoom(&area, 1. + delta, x, y);
                    }
                    Action::Press(at) if self.zoomed() => self.motion = Motion::Drag(at),
                    Action::Arrow(key, _) => match key {
                        Direction::Left => self.pan(&area, line, 0.),
                        Direction::Right => self.pan(&area, -line, 0.),
                        Direction::Up => self.pan(&area, 0., line),
                        Direction::Down => self.pan(&area, 0., -line),
                    },
                    _ => (),
                }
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
            let failed = self
                .unread_files
                .get(&key)
                .is_some_and(|(_, state)| matches!(state, Unread::Absent | Unread::Failed));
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
        let Some(file) = files.get(selected).cloned() else {
            return;
        };
        self.enlarge(Some(Enlarged::Gallery(Gallery::open(files, selected))));
        if self.plays_video(&file) {
            self.watch_video(&file, Place::Gallery, cx);
        }
        cx.notify();
    }

    pub(crate) fn picture_action(&mut self, action: Action, cx: &mut Context<Self>) {
        let Some(Enlarged::Gallery(gallery)) = self.enlarged.as_mut() else {
            return;
        };
        let file = gallery.file();
        let size = self
            .shown_files
            .get(&(file.path.clone(), file.snapshot))
            .and_then(|s| s.picture.as_ref())
            .map(|p| p.size);
        let state = |g: &Gallery| (g.room, g.selected, g.detail, g.dragging());
        let before = state(gallery);
        gallery.apply(action, size, self.layout.pixels(design::POINTER.row));
        let after = state(gallery);
        if after.1 != before.1 {
            self.leave_gallery_video();
        }
        if after != before {
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests;
