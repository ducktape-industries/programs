//! One open selection for one attachment or several, sent or still staged in a composer, the
//! colours read for its ground, and handoff to the device viewer.
use crate::{
    Conversation,
    attach::{
        Enlarged, FileKey, Opening, Picture, Place, Unread,
        files::{Files, Landed},
    },
    composer::{Attaching, Target, attachments::on_its_way},
    words,
};
use conversations_contract::message::Attachment;
use std::sync::Arc;
use view::motion::{Moves, Timing};
use view::prelude::*;
use view::wire::interactivity::TouchPhase;

pub(crate) const BETWEEN: f32 = 24.;

pub(crate) fn pictured(
    on_the_device: Option<&Arc<Image>>,
    in_files: Option<&Picture>,
) -> Option<(view::Img, (u32, u32))> {
    let held = on_the_device.and_then(|photo| {
        let size = view::picture::picture_size(photo.bytes())?;
        Some((view::img(photo.clone()), size))
    });
    held.or_else(|| in_files.map(|kept| (blob_img(kept.blobs.clone()), kept.size)))
}

pub(crate) struct Gallery {
    from: String,
    pub(crate) files: Vec<Attachment>,
    photos: Vec<Option<Arc<Image>>>,
    pub(crate) selected: usize,
    room: Option<Bounds<Pixels>>,
    detail: Option<Detail>,
    motion: Motion,
    grounds: Vec<Ground>,
    soaking: Option<Soaking>,
    line: Option<ScrollHandle>,
    pub(crate) telling: design::Results,
    /// The file that was last refused a place on this device, and why.
    pub(crate) unsaved: Option<(FileKey, String)>,
}

/// The files a gallery's colours are read of, one at a time.
struct Soaking {
    files: view::Entity<Files>,
    reading: Option<Task<()>>,
    _landed: Subscription,
}

/// What a file's ground is drawn of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ground {
    Unread,
    Plain,
    Tones { upper: [u8; 3], lower: [u8; 3] },
}

impl Ground {
    fn of(halves: &[[u8; 4]]) -> Self {
        let &[[red, green, blue, _], [r, g, b, _]] = halves else {
            return Self::Plain;
        };
        Self::Tones {
            upper: [red, green, blue],
            lower: [r, g, b],
        }
    }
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
    Swipe(Swipe),
}

/// A finger's way across since it came down, and which way across it last went.
#[derive(Clone, Copy)]
struct Swipe {
    x: f32,
    y: f32,
    toward: f32,
}

impl Swipe {
    fn on(self, x: f32, y: f32) -> Self {
        Self {
            x: self.x + x,
            y: self.y + y,
            toward: if x == 0. { self.toward } else { x },
        }
    }

    fn across(self) -> Option<Step> {
        let step = match self.x < 0. {
            true => Step::Next,
            false => Step::Previous,
        };
        (self.x.abs() > self.y.abs()).then_some(step)
    }

    fn turns(self) -> Option<Step> {
        self.across().filter(|_| self.x * self.toward > 0.)
    }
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

/// A picture of a post, by the files it is drawn among and its turn there.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct PicturePlace<'a> {
    pub(crate) files: &'a str,
    pub(crate) at: usize,
}

/// What a picture's place holds: the picture, by the name it opens under, or nothing while it is
/// seen whole. One beside it keeps its place and has no name, so that only the one opened moves.
pub(crate) enum InPlace {
    Named(String),
    Beside,
    Gone,
}

const OPENS: Timing = design::along(380, 0, [0.2, 0.0, 0.0, 1.0]);

/// The picture going from its place to whole and back, over all of its view until it has come.
pub(crate) fn opens_in_place(name: String) -> view::motion::Motion {
    view::motion::Motion {
        moves: Some(Moves {
            timing: OPENS,
            name: Some(name),
            above: true,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The picture seen whole: its file, and the place it opened from, which stands empty meanwhile.
#[derive(PartialEq)]
pub(crate) struct Up {
    from: String,
    at: usize,
    file: Attachment,
}

impl Up {
    pub(crate) fn place(&self) -> PicturePlace<'_> {
        PicturePlace {
            files: &self.from,
            at: self.at,
        }
    }

    pub(crate) fn shows(&self, file: &Attachment) -> bool {
        self.file == *file
    }
}

impl PicturePlace<'_> {
    pub(crate) fn name(&self) -> String {
        format!("picture/{}/{}", self.files, self.at)
    }

    pub(crate) fn holds(&self, seen: Option<PicturePlace<'_>>) -> InPlace {
        match seen.filter(|seen| seen.files == self.files) {
            None => InPlace::Named(self.name()),
            Some(seen) if seen.at == self.at => InPlace::Gone,
            Some(_) => InPlace::Beside,
        }
    }
}

impl Gallery {
    fn open(from: String, files: Vec<Attachment>, selected: usize) -> Self {
        let grounds = vec![Ground::Unread; files.len()];
        Self {
            from,
            photos: vec![None; files.len()],
            files,
            selected,
            room: None,
            detail: None,
            motion: Motion::Idle,
            grounds,
            soaking: None,
            line: None,
            telling: design::Results::default(),
            unsaved: None,
        }
    }

    fn soaked_from(mut self, files: &view::Entity<Files>, cx: &mut Context<Self>) -> Self {
        let landed = cx.subscribe(files, |gallery, _, _: &Landed, cx| {
            gallery.read_grounds(cx);
        });
        self.soaking = Some(Soaking {
            files: files.clone(),
            reading: None,
            _landed: landed,
        });
        self.read_grounds(cx);
        self
    }

    fn read_grounds(&mut self, cx: &mut Context<Self>) {
        let soaking = self.soaking.as_ref();
        let Some(soaking) = soaking.filter(|soaking| soaking.reading.is_none()) else {
            return;
        };
        let next = {
            let files = soaking.files.get();
            let unread = (self.near())
                .filter(|&at| files.host_shrinks_pictures && self.grounds[at] == Ground::Unread);
            let mut read =
                unread.filter_map(|at| Some((at, files.picture_blobs(&self.files[at])?)));
            read.next()
        };
        let Some((at, picture)) = next else {
            return;
        };
        let ask = picture.map(|blobs| {
            cx.host().ask::<FileShrink>(ShrinkPicture {
                blobs,
                columns: 1,
                rows: 2,
            })
        });
        let reading = cx.spawn(async move |this, cx| {
            let ground = match ask {
                Some(ask) => ask.await.map_or(Ground::Plain, |cells| Ground::of(&cells)),
                None => Ground::Plain,
            };
            let _ = this.update(cx, |gallery, cx| gallery.ground_read(at, ground, cx));
        });
        if let Some(soaking) = &mut self.soaking {
            soaking.reading = Some(reading);
        }
    }

    fn ground_read(&mut self, at: usize, ground: Ground, cx: &mut Context<Self>) {
        self.grounds[at] = ground;
        if let Some(soaking) = &mut self.soaking {
            soaking.reading = None;
        }
        self.read_grounds(cx);
        cx.notify();
    }

    pub(crate) fn landed(
        &mut self,
        staged: &Attachment,
        landed: &Attachment,
        cx: &mut Context<Self>,
    ) {
        if let Some(file) = self.files.iter_mut().find(|file| *file == staged) {
            *file = landed.clone();
            self.read_grounds(cx);
            cx.notify();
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

    pub(crate) fn place(&self) -> PicturePlace<'_> {
        PicturePlace {
            files: &self.from,
            at: self.selected,
        }
    }

    pub(crate) fn zoomed(&self) -> bool {
        self.detail.is_some()
    }

    pub(crate) fn dragging(&self) -> bool {
        matches!(self.motion, Motion::Drag(_))
    }

    pub(crate) fn near(&self) -> impl Iterator<Item = usize> + use<> {
        let last = self.files.len();
        let (here, before) = (self.selected, self.selected.checked_sub(1));
        [Some(here), Some(here + 1), before]
            .into_iter()
            .flatten()
            .filter(move |&at| at < last)
    }

    fn page(&self) -> Option<f32> {
        self.room.map(|room| f32::from(room.size.width) + BETWEEN)
    }

    pub(crate) fn held(&self) -> Option<f32> {
        let Motion::Swipe(swipe) = self.motion else {
            return None;
        };
        let (step, page) = (swipe.across()?, self.page()?);
        self.can_step(step).then(|| swipe.x.clamp(-page, page))
    }

    pub(crate) fn left(&self, at: usize) -> Option<f32> {
        let pages_on = at as f32 - self.selected as f32;
        Some(pages_on * self.page()? + self.held().unwrap_or_default())
    }

    pub(crate) fn covers(&self, at: usize) -> f32 {
        let turned = match (self.held(), self.page()) {
            (Some(held), Some(page)) => -held / page,
            _ => 0.,
        };
        (self.selected as f32 + turned - at as f32 + 1.).clamp(0., 1.)
    }

    pub(crate) fn ground(&self, at: usize) -> Ground {
        self.grounds[at]
    }

    pub(crate) fn below(&self, size: Option<(u32, u32)>) -> Option<f32> {
        let room = f32::from(self.room?.size.height);
        let picture = size.and_then(|size| self.draw(size));
        Some(picture.map_or(room, |draw| (draw.top + draw.height).min(room)))
    }

    pub(crate) fn wide(&self) -> f32 {
        self.room.map_or(0., |room| f32::from(room.size.width))
    }

    pub(crate) fn draw(&self, size: (u32, u32)) -> Option<Draw> {
        self.drawn_at(self.detail, size)
    }

    pub(crate) fn draw_beside(&self, size: (u32, u32)) -> Option<Draw> {
        self.drawn_at(None, size)
    }

    fn drawn_at(&self, detail: Option<Detail>, size: (u32, u32)) -> Option<Draw> {
        let area = Area::new(self.room?, size)?;
        let detail = detail.unwrap_or_else(|| area.fitted());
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
            self.motion = Motion::Swipe(Swipe { x, y, toward: x });
            return;
        }
        let Motion::Swipe(swipe) = self.motion else {
            return;
        };
        let swipe = swipe.on(x, y);
        if matches!(phase, TouchPhase::Moved) {
            self.motion = Motion::Swipe(swipe);
            return;
        }
        self.motion = Motion::Idle;
        if let Some(step) = swipe.turns() {
            self.select(step);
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
    fn shows_whole(&self, files: &[Attachment], selected: usize, touch: bool) -> bool {
        let held = self.files();
        let drawn = |file: &Attachment| {
            let shown = held.shown(file);
            shown.is_some_and(|shown| shown.picture.is_some())
        };
        !touch || (held.host_shrinks_pictures && files.get(selected).is_some_and(drawn))
    }

    pub(crate) fn opens(&self, files: &[Attachment], selected: usize, touch: bool) -> bool {
        self.shows_whole(files, selected, touch) || self.gallery_ready(files)
    }

    pub(crate) fn see(
        &mut self,
        from: String,
        files: Vec<Attachment>,
        selected: usize,
        line: Option<ScrollHandle>,
        touch: bool,
        cx: &mut Context<Self>,
    ) {
        match self.shows_whole(&files, selected, touch) {
            true => self.open_gallery(from, files, selected, line, cx),
            false => self.preview_gallery(files, selected, cx),
        }
    }

    pub(crate) fn see_staged(&mut self, target: &Target, id: u64, cx: &mut Context<Self>) {
        let Some(staged) = self.staged_pictures(&target.key(), id) else {
            return;
        };
        let held = self.files_held().clone();
        let gallery = cx.new(|cx| staged.soaked_from(&held, cx));
        self.enlarge(Some(Enlarged::Gallery(gallery)));
        cx.notify();
    }

    fn staged_pictures(&self, key: &str, id: u64) -> Option<Gallery> {
        let held = self.files();
        let shows = held.shows.unwrap_or_default();
        let draft = self.drafts.get(key)?;
        let staged: Vec<_> = (draft.attachments.iter())
            .filter(|file| !file.sent && file.is_picture(shows))
            .filter(|file| {
                let kept = file.read_as().and_then(|read| held.picture(read));
                pictured(file.photo.as_ref(), kept.as_ref()).is_some()
            })
            .collect();
        let selected = staged.iter().position(|file| file.id == id)?;
        let named = |file: &&Attaching| match file.read_as() {
            Some(read) => read.clone(),
            None => on_its_way(key, file),
        };
        let files = staged.iter().map(named).collect();
        Some(Gallery {
            photos: staged.iter().map(|file| file.photo.clone()).collect(),
            ..Gallery::open(key.to_owned(), files, selected)
        })
    }

    pub(crate) fn pictured(&self, gallery: &Gallery, at: usize) -> Option<(view::Img, (u32, u32))> {
        let kept = self.files().picture(&gallery.files[at]);
        pictured(gallery.photos[at].as_ref(), kept.as_ref())
    }

    fn gallery_ready(&self, files: &[Attachment]) -> bool {
        let held = self.files();
        files.iter().all(|file| {
            let ready = (held.shown(file)).is_some_and(|shown| shown.chunks.is_some());
            let failed = matches!(held.unread(file), Some(Unread::Absent | Unread::Failed));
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
        let held = self.files();
        let items = files
            .iter()
            .map(|file| SaveFile {
                name: file.name.clone(),
                blobs: held.chunks(file).unwrap_or_default(),
            })
            .collect();
        drop(held);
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

    pub(crate) fn picture_up(&self) -> Option<&Up> {
        self.up.as_ref()
    }

    pub(crate) fn settle_picture_up(&mut self) -> bool {
        let up = self.seen_whole();
        let moved = self.up != up;
        self.up = up;
        moved
    }

    fn seen_whole(&self) -> Option<Up> {
        let Some(Enlarged::Gallery(gallery)) = &self.enlarged else {
            return None;
        };
        let gallery = gallery.get();
        let (_, size) = self.pictured(&gallery, gallery.selected)?;
        gallery.draw(size)?;
        Some(Up {
            from: gallery.from.clone(),
            at: gallery.selected,
            file: gallery.file().clone(),
        })
    }

    pub(crate) fn open_gallery(
        &mut self,
        from: String,
        files: Vec<Attachment>,
        selected: usize,
        line: Option<ScrollHandle>,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = files.get(selected).cloned() else {
            return;
        };
        let held = self.files_held().clone();
        let gallery = Gallery {
            line,
            ..Gallery::open(from, files, selected)
        };
        let gallery = cx.new(|cx| gallery.soaked_from(&held, cx));
        self.enlarge(Some(Enlarged::Gallery(gallery)));
        held.update(cx, |files, cx| {
            if files.plays_video(&file) {
                files.watch_video(&file, Place::Gallery, cx);
            }
        });
        cx.notify();
    }

    pub(crate) fn picture_action(&mut self, action: Action, cx: &mut Context<Self>) {
        let Some(Enlarged::Gallery(gallery)) = &self.enlarged else {
            return;
        };
        let size = {
            let seen = gallery.get();
            self.pictured(&seen, seen.selected).map(|(_, size)| size)
        };
        let row = self.layout.pixels(design::POINTER.row);
        let zooms = matches!(action, Action::Fit | Action::Grow | Action::Shrink);
        let stepped = gallery.update(cx, |gallery, cx| {
            let state = |g: &Gallery| (g.room, g.selected, g.detail, g.dragging(), g.held());
            let before = state(gallery);
            gallery.apply(action, size, row);
            let after = state(gallery);
            if after != before {
                cx.notify();
            }
            let stepped = after.1 != before.1;
            if stepped {
                gallery.read_grounds(cx);
            }
            let told = match (stepped, zooms & (after != before)) {
                (true, _) => Some(words::with_state(
                    &gallery.file().name,
                    Some(&words::of_files(gallery.selected + 1, gallery.files.len())),
                )),
                (false, true) => size
                    .and_then(|size| gallery.draw(size))
                    .map(|draw| words::zoomed(draw.factor)),
                (false, false) => None,
            };
            if let Some(told) = told {
                gallery.telling.say(told);
            }
            stepped
        });
        if stepped {
            let seen = gallery.get();
            if let Some(line) = &seen.line {
                self.slide_line(line, &seen.files, seen.selected);
            }
            drop(seen);
            self.leave_gallery_video();
        }
        if self.settle_picture_up() {
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests;
