//! What is seen of a canvas: where the paper it is drawn on lies in the window, and the camera over
//! it, which goes to a frame or to all of them and is then moved by hand.
use canvas_document::Area;
use grida::math2::rect::Rectangle;
use grida::math2::transform::AffineTransform;
use std::collections::BTreeMap;
use std::ops::Range;
use view::prelude::*;

/// Room left round what the camera goes to, where it is not alone on the paper.
const MARGIN: f32 = 24.;
const LEAST_SCALE: f32 = 0.01;
const MOST_SCALE: f32 = 64.;

/// How many times as large as it was drawn a frame is shown, before it is drawn anew under the hand
/// that still zooms. Larger it is no likeness any more, and smaller each letter is a picture with too
/// few of its points left, which flickers as it moves.
const STRETCHES: Range<f32> = 0.5..4.;

/// How far from the edge of the ground under the paper the paper is laid down on it.
pub const ROOM: f32 = 50_000.;

/// How far from there it is taken back.
const FAR: f32 = ROOM / 2.;

/// More than this at once is no hand's move, but the ground's taken back.
const LEAP: f32 = FAR * 0.8;

/// Less than this is no move, but two sums that were rounded apart.
const STILL: f32 = 0.05;

/// Puts each area under the one before it, their middles in one line.
pub fn stack(areas: &mut [(String, Area)]) {
    let widest = areas
        .iter()
        .map(|(_, area)| area.size[0])
        .fold(0., f32::max);
    let mut top = 0.;
    for (_, area) in areas {
        area.at = [(widest - area.size[0]) / 2., top];
        top += area.size[1];
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub pan: [f32; 2],
    pub scale: f32,
}

/// Where a paper is that was sent nowhere yet.
const ALL_OF_IT: Camera = Camera {
    pan: [0., 0.],
    scale: 1.,
};

/// What a frame was drawn for.
#[derive(Clone, Copy)]
struct Drawn {
    scale: f32,
    /// What of the canvas its pictures were made for.
    area: Rectangle,
}

/// How a frame in sight is shown in what is laid out ([`Stage::laid`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub at: [f32; 2],
    /// The zoom it is drawn at, and how many times as large as that it is laid out.
    pub scale: f32,
    pub stretch: f32,
    /// What of the canvas its pictures are made for.
    pub area: Rectangle,
}

#[derive(Default)]
pub struct Stage {
    origin: [f32; 2],
    size: [f32; 2],
    camera: Option<Camera>,
    /// What the camera goes to once the paper's size is known, and again as that size changes, till
    /// a hand moves it.
    goes_to: Option<Area>,
    has_margin: bool,
    /// Whether what it goes to is read from the top down: fitted by its width alone.
    reads_down: bool,
    /// What each frame in sight was drawn for. Every size of a text has its lines set and its letters
    /// drawn anew and every picture its pixels made, which is nearly all that a step of a zoom costs,
    /// so till the hand is done they are those drawn before, larger or smaller.
    drawn: BTreeMap<String, Drawn>,
    /// Where the camera stood as a hand began to zoom that is not done yet.
    held: Option<Camera>,
    /// Where the ground under the paper begins, on the paper.
    ground: Option<[f32; 2]>,
    /// Whether what moved the ground last was meant to zoom.
    has_zoomed: bool,
    /// What a hand moved by and is not seen yet, less than a point.
    rest: [f32; 2],
}

impl Stage {
    /// Whether some paper is left round what the camera goes to.
    pub fn margin(&mut self, has_margin: bool) {
        self.has_margin = has_margin;
    }

    /// Whether what the camera goes to is read from the top down, as large as its width lets it
    /// be, and not all of it at once.
    pub fn reads_down(&mut self, reads_down: bool) {
        self.reads_down = reads_down;
    }

    /// Whether a hand moved the camera from what it went to.
    pub fn is_moved(&self) -> bool {
        self.camera.is_some() && self.goes_to.is_none()
    }

    /// Zooms as a wheel turned by `by` does, round `at`.
    pub fn wheel_zoom(&mut self, at: view::Point<Pixels>, by: f32) {
        self.zoom(at, (by / self.size[1].max(1.)).exp());
    }

    /// Takes where the paper lies now, and says whether what is seen moved with it.
    pub fn placed(&mut self, bounds: &Bounds<Pixels>) -> bool {
        self.origin = [bounds.origin.x.into(), bounds.origin.y.into()];
        let size = [bounds.size.width.into(), bounds.size.height.into()];
        let is_another = self.size != size;
        self.size = size;
        is_another && self.settle()
    }

    /// Takes where the ground under the paper lies now. What a hand moved it by, the camera is moved
    /// by. Answers whether the ground is to be taken back to where the paper is laid down on it.
    pub fn grounded(&mut self, bounds: &Bounds<Pixels>) -> bool {
        let at = self.on_paper(bounds.origin);
        let Some(was) = self.ground.replace(at) else {
            return true;
        };
        let by = [at[0] - was[0], at[1] - was[1]];
        let within = |far: f32| by.iter().all(|by| by.abs() < far);
        if within(STILL) {
            self.ground = Some(was);
            return false;
        }
        let is_by_hand = within(LEAP);
        if is_by_hand && !std::mem::take(&mut self.has_zoomed) {
            self.pan(by);
        }
        let is_far = |at: [f32; 2]| at.iter().any(|at| (at + ROOM).abs() >= FAR);
        is_far(at) && !(is_by_hand && is_far(was))
    }

    /// Takes whether the wheel that was turned zooms, for the ground hears it too.
    pub fn wheeled(&mut self, zooms: bool) {
        self.has_zoomed = zooms;
    }

    /// Goes to `area`, and says whether what is seen moved. With none to go to it is sent nowhere yet,
    /// and what it saw of the canvas before is not where a hand moved it on the next.
    pub fn go_to(&mut self, area: Option<Area>) -> bool {
        self.held(false);
        self.goes_to = area;
        match area {
            Some(_) => self.settle(),
            None => self.camera.take().is_some(),
        }
    }

    fn settle(&mut self) -> bool {
        let Some(area) = self.goes_to else {
            return false;
        };
        let holds = |size: [f32; 2]| size.iter().all(|side| *side > 0.);
        if !holds(self.size) || !holds(area.size) {
            return false;
        }
        let margin = match self.has_margin {
            true => MARGIN.min(self.size[0] / 20.).min(self.size[1] / 20.),
            false => 0.,
        };
        let fits = |axis: usize| (self.size[axis] - margin * 2.) / area.size[axis];
        let scale = match self.reads_down {
            true => fits(0),
            false => fits(0).min(fits(1)),
        };
        let pan = std::array::from_fn(|axis| {
            let spare = match self.reads_down && axis == 1 {
                true => margin * 2.,
                false => self.size[axis] - area.size[axis] * scale,
            };
            spare / 2. - area.at[axis] * scale
        });
        self.stands_at(Camera { pan, scale })
    }

    /// Stands at `camera`, and says whether it stood elsewhere.
    fn stands_at(&mut self, camera: Camera) -> bool {
        self.camera.replace(camera) != Some(camera)
    }

    /// Moves what is seen by whole points of the screen, and keeps the rest for the next move: moved by
    /// a part of one, every edge would be rounded anew and every frame in sight drawn again.
    pub fn pan(&mut self, by: [f32; 2]) {
        let Some(camera) = &mut self.camera else {
            return;
        };
        for (axis, by) in by.into_iter().enumerate() {
            let by = self.rest[axis] + by;
            camera.pan[axis] += by.trunc();
            self.rest[axis] = by.fract();
        }
        self.goes_to = None;
    }

    /// Where a point of the window is on the paper.
    pub fn on_paper(&self, at: view::Point<Pixels>) -> [f32; 2] {
        let [left, top] = self.origin;
        [f32::from(at.x) - left, f32::from(at.y) - top]
    }

    /// Where a point of the paper is in the window.
    pub fn in_window(&self, at: [f32; 2]) -> view::Point<Pixels> {
        let [x, y] = std::array::from_fn(|axis| px(self.origin[axis] + at[axis]));
        view::Point { x, y }
    }

    /// Where a point of the paper is on the canvas.
    pub fn on_canvas(&self, at: [f32; 2]) -> [f32; 2] {
        let camera = self.camera.unwrap_or(ALL_OF_IT);
        std::array::from_fn(|axis| (at[axis] - camera.pan[axis]) / camera.scale)
    }

    /// The canvas on the paper, as Grida has it.
    pub fn view(&self) -> AffineTransform {
        let camera = self.camera.unwrap_or(ALL_OF_IT);
        let [x, y] = camera.pan;
        AffineTransform::from_acebdf(camera.scale, 0., x, 0., camera.scale, y)
    }

    pub fn camera(&self) -> Option<Camera> {
        self.camera
    }

    pub fn scale(&self) -> f32 {
        self.camera.unwrap_or(ALL_OF_IT).scale
    }

    pub fn size(&self) -> [f32; 2] {
        self.size
    }

    /// What of the canvas is seen.
    pub fn seen_area(&self) -> Area {
        let at = self.on_canvas([0., 0.]);
        let end = self.on_canvas(self.size);
        Area {
            at,
            size: [end[0] - at[0], end[1] - at[1]],
        }
    }

    /// What of the canvas is seen, as Grida has a box.
    pub fn seen_box(&self) -> Rectangle {
        let Area { at, size } = self.seen_area();
        Rectangle::from_xywh(at[0], at[1], size[0], size[1])
    }

    /// Whether all that is seen is in `drawn`, but for what was rounded.
    fn sees_within(&self, drawn: &Rectangle) -> bool {
        let seen = self.seen_box();
        let within = |from: f32, side: f32, at: f32, seen: f32| {
            let rounded = side * 1e-3;
            at >= from - rounded && at + seen <= from + side + rounded
        };
        within(drawn.x, drawn.width, seen.x, seen.width)
            && within(drawn.y, drawn.height, seen.y, seen.height)
    }

    /// Moves no further than it takes to have `area` in sight, or its beginning.
    pub fn reveal(&mut self, area: Area) {
        let scale = self.scale();
        let seen = self.seen_area();
        let by = |axis: usize| {
            let start = area.at[axis] - seen.at[axis];
            let end = start + area.size[axis] - seen.size[axis];
            match () {
                () if start < 0. => start,
                () if end > 0. => end.min(start),
                () => 0.,
            }
        };
        let by = [by(0), by(1)];
        if by != [0., 0.] {
            self.pan([-by[0] * scale, -by[1] * scale]);
        }
    }

    /// Shows `area` as large as the paper has room for with `margin` left round it, and stays there.
    pub fn look_at(&mut self, area: Area, margin: f32) {
        let fits = |axis: usize| (self.size[axis] - margin * 2.).max(1.) / area.size[axis].max(1.);
        let scale = fits(0).min(fits(1)).clamp(LEAST_SCALE, MOST_SCALE);
        let pan = std::array::from_fn(|axis| {
            self.size[axis] / 2. - (area.at[axis] + area.size[axis] / 2.) * scale
        });
        self.stands_at(Camera { pan, scale });
        self.goes_to = None;
    }

    /// Takes whether a hand zooms from here on, till it is said to be done. Once it is, what is seen is
    /// drawn anew.
    pub fn held(&mut self, is_held: bool) {
        self.held = is_held.then(|| self.laid());
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    /// The camera all that is seen is laid out for. While a hand zooms it stays the one there was, and
    /// all is only shown elsewhere, for what is laid out a part of a point further has every edge
    /// rounded anew.
    pub fn laid(&self) -> Camera {
        self.held.or(self.camera).unwrap_or(ALL_OF_IT)
    }

    /// How far from where it is laid out all that is seen is shown, and how many times as large.
    pub fn moved(&self) -> ([f32; 2], f32) {
        let (camera, laid) = (self.camera.unwrap_or(ALL_OF_IT), self.laid());
        let by = std::array::from_fn(|axis| camera.pan[axis] - laid.pan[axis]);
        (by, camera.scale / laid.scale)
    }

    /// How each of `frames` is shown that is in sight. While a hand zooms it is as it was drawn before,
    /// as long as that is a likeness. Past it a frame is drawn anew, but one of them at a step, the
    /// furthest past it first: those seen together get there together, and all at once they would
    /// halt the hand.
    pub fn shows(&mut self, frames: &[(&str, Area)]) -> Vec<Option<Shown>> {
        let mut before = std::mem::take(&mut self.drawn);
        if !self.is_held() {
            before.clear();
        }
        let (now, laid) = (self.scale(), self.laid());
        let anew = Drawn {
            scale: now,
            area: self.made_for(now),
        };
        let mut drawn = BTreeMap::new();
        for (id, _) in frames.iter().filter(|(_, area)| self.seen(*area).is_some()) {
            drawn.insert(id.to_string(), before.remove(*id).unwrap_or(anew));
        }
        let past = |drawn: &Drawn| {
            let stretch = now / drawn.scale;
            (STRETCHES.start / stretch).max(stretch / STRETCHES.end)
        };
        let furthest = drawn
            .values_mut()
            .max_by(|one, other| past(one).total_cmp(&past(other)));
        if let Some(furthest) = furthest.filter(|drawn| past(drawn) >= 1.) {
            *furthest = anew;
        }
        for drawn in drawn.values_mut() {
            if !self.sees_within(&drawn.area) {
                drawn.area = self.made_for(drawn.scale);
            }
        }
        let shown = frames.iter().map(|(id, area)| {
            let drawn = drawn.get(*id)?;
            Some(Shown {
                at: area.at.map(|at| at * laid.scale),
                scale: drawn.scale,
                stretch: laid.scale / drawn.scale,
                area: drawn.area,
            })
        });
        let shown = shown.collect();
        self.drawn = drawn;
        shown
    }

    /// What of the canvas the pictures of a frame drawn at `drawn` are made for: as much as is seen at
    /// that zoom, round the middle of what is, and on the way out as much as is seen by when it is
    /// drawn anew.
    fn made_for(&self, drawn: f32) -> Rectangle {
        let scale = match self.scale() < drawn {
            true => (drawn * STRETCHES.start).min(self.scale()),
            false => drawn,
        };
        let [x, y] = self.on_canvas(self.size.map(|side| side / 2.));
        let [width, height] = self.size.map(|side| side / scale);
        Rectangle::from_xywh(x - width / 2., y - height / 2., width, height)
    }

    /// Zooms by `factor` round `at`, a point of the window, as a hand does.
    pub fn zoom(&mut self, at: view::Point<Pixels>, factor: f32) {
        self.zoom_at(self.on_paper(at), factor);
    }

    /// Zooms by `factor` round `at`, a point of the paper.
    pub fn zoom_at(&mut self, at: [f32; 2], factor: f32) {
        let Some(camera) = self.camera else {
            return;
        };
        let scale = (camera.scale * factor).clamp(LEAST_SCALE, MOST_SCALE);
        let factor = scale / camera.scale;
        if !factor.is_finite() {
            return;
        }
        let pan = std::array::from_fn(|axis| at[axis] - (at[axis] - camera.pan[axis]) * factor);
        self.stands_at(Camera { pan, scale });
        self.goes_to = None;
    }

    /// Zooms by `factor` round the paper's middle.
    pub fn zoom_middle(&mut self, factor: f32) {
        self.zoom_at([self.size[0] / 2., self.size[1] / 2.], factor);
    }

    /// Where `area` lies on the paper, where any of it is seen.
    pub fn seen(&self, area: Area) -> Option<[f32; 2]> {
        let camera = self.camera?;
        let at: [f32; 2] =
            std::array::from_fn(|axis| camera.pan[axis] + area.at[axis] * camera.scale);
        let is_seen = (0..2).all(|axis| {
            at[axis] < self.size[axis] && at[axis] + area.size[axis] * camera.scale > 0.
        });
        is_seen.then_some(at)
    }

    /// The zoom that shows the canvas as large as it was drawn, in hundredths.
    pub fn percent(&self) -> Option<u32> {
        self.camera
            .map(|camera| (camera.scale * 100.).round() as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, side: f32) -> Bounds<Pixels> {
        let origin = view::Point { x: px(x), y: px(y) };
        let size = view::Size {
            width: px(side),
            height: px(side),
        };
        Bounds { origin, size }
    }

    fn ground(stage: &mut Stage, x: f32, y: f32) -> bool {
        stage.grounded(&at(x, y, ROOM * 2.))
    }

    /// A paper of 100 by 100 that shows a frame of 100 by 100 whole, its ground laid down.
    fn laid() -> Stage {
        let mut stage = Stage::default();
        stage.placed(&at(10., 20., 100.));
        stage.go_to(Some(Area {
            at: [0., 0.],
            size: [100., 100.],
        }));
        assert!(ground(&mut stage, 10., 20.), "it lies at its start");
        assert!(!ground(&mut stage, 10. - ROOM, 20. - ROOM));
        stage
    }

    #[test]
    fn what_a_gesture_moves_the_ground_by_moves_the_camera_and_nothing_else_does() {
        let mut stage = laid();
        assert_eq!(stage.on_canvas([0., 0.]), [0., 0.]);
        // The page goes, and the paper with all that is under it.
        stage.placed(&at(10., -300., 100.));
        assert!(!ground(&mut stage, 10. - ROOM, -300. - ROOM));
        assert_eq!(stage.on_canvas([0., 0.]), [0., 0.]);
        assert!(!stage.is_moved());
        assert!(!ground(&mut stage, 4. - ROOM, -340. - ROOM));
        assert_eq!(stage.on_canvas([0., 0.]), [6., 40.]);
        assert!(stage.is_moved());
    }

    #[test]
    fn a_column_is_read_from_its_top_as_wide_as_the_paper() {
        let area = |width, height| Area {
            at: [700., 300.],
            size: [width, height],
        };
        let mut areas = [
            ("a".into(), area(200., 100.)),
            ("b".into(), area(50., 300.)),
        ];
        stack(&mut areas);
        let [(_, one), (_, two)] = &areas;
        assert_eq!([one.at, two.at], [[0., 0.], [75., 100.]]);
        let mut stage = laid();
        stage.reads_down(true);
        stage.go_to(Some(one.with(*two)));
        assert_eq!(stage.scale(), 0.5);
        assert_eq!(stage.on_canvas([0., 0.]), [0., 0.]);
        stage.reads_down(false);
        stage.go_to(Some(one.with(*two)));
        assert_eq!(stage.scale(), 0.25);
    }

    #[test]
    fn a_wheel_that_zooms_moves_nothing_by_the_ground_it_moved() {
        let mut stage = laid();
        stage.wheeled(true);
        assert!(!ground(&mut stage, 10. - ROOM, 60. - ROOM));
        assert_eq!(stage.on_canvas([0., 0.]), [0., 0.]);
        stage.wheeled(false);
        assert!(!ground(&mut stage, 10. - ROOM, 50. - ROOM));
        assert_eq!(stage.on_canvas([0., 0.]), [0., 10.]);
    }

    #[test]
    fn a_hand_that_zooms_is_shown_what_was_drawn_till_it_is_done_or_that_is_no_likeness() {
        let mut stage = laid();
        let middle = view::Point {
            x: px(60.),
            y: px(70.),
        };
        let area = Area {
            at: [45., 45.],
            size: [10., 10.],
        };
        let is_shown_drawn_at = |stage: &mut Stage, drawn: f32| {
            let shown = stage.shows(&[("a", area)])[0].unwrap();
            let (laid, (by, stretch)) = (stage.laid(), stage.moved());
            let at: [f32; 2] =
                std::array::from_fn(|axis| laid.pan[axis] + by[axis] + shown.at[axis] * stretch);
            let seen = stage.seen(area).unwrap();
            let is_there = |axis: usize| (at[axis] - seen[axis]).abs() < 1e-3;
            assert!(is_there(0) && is_there(1), "{at:?} is not {seen:?}");
            assert_eq!(shown.scale, drawn);
            let large = shown.scale * shown.stretch * stretch;
            assert!((large / stage.scale() - 1.).abs() < 1e-6, "{large}");
            let least = if stage.scale() < drawn {
                STRETCHES.start
            } else {
                1.
            };
            assert_eq!(shown.area.width, 100. / (drawn * least));
            assert!(stage.sees_within(&shown.area));
        };
        stage.zoom(middle, 2.);
        is_shown_drawn_at(&mut stage, 2.);
        stage.held(true);
        stage.zoom(middle, 1.5);
        is_shown_drawn_at(&mut stage, 2.);
        stage.zoom(middle, 3.);
        is_shown_drawn_at(&mut stage, 9.);
        stage.zoom(middle, 2.);
        is_shown_drawn_at(&mut stage, 9.);
        stage.zoom(middle, 0.75);
        is_shown_drawn_at(&mut stage, 9.);
        stage.zoom(middle, 0.5);
        is_shown_drawn_at(&mut stage, 9.);
        stage.zoom(middle, 0.5);
        is_shown_drawn_at(&mut stage, 3.375);
        stage.zoom(middle, 2.);
        is_shown_drawn_at(&mut stage, 3.375);
        stage.held(false);
        is_shown_drawn_at(&mut stage, 6.75);
    }

    /// A frame that is in sight wherever the camera goes.
    const WIDE: Area = Area {
        at: [-1e4, -1e4],
        size: [2e4, 2e4],
    };

    /// A picture is made of what the canvas is drawn for, so another at each step would be made anew.
    #[test]
    fn what_a_frame_is_drawn_for_stays_while_a_hand_zooms_in_on_any_part_of_it() {
        let corners = [(10., 20.), (110., 20.), (110., 120.), (10., 120.)];
        for (x, y) in corners {
            let mut stage = laid();
            let drawn = stage.shows(&[("wide", WIDE)])[0].unwrap().area;
            stage.held(true);
            for _ in 0..6 {
                stage.zoom(view::Point { x: px(x), y: px(y) }, 1.2);
                assert_eq!(stage.shows(&[("wide", WIDE)])[0].unwrap().area, drawn);
            }
            stage.pan([-500., 0.]);
            let made_for = stage.shows(&[("wide", WIDE)])[0].unwrap().area;
            assert!(stage.sees_within(&made_for));
        }
    }

    /// What is laid out elsewhere or for another part of the canvas is drawn anew, all of it.
    #[test]
    fn a_hand_that_zooms_out_is_shown_what_was_drawn_where_that_was_laid_out() {
        for (x, y) in [(60., 70.), (10., 20.), (110., 120.)] {
            let mut stage = laid();
            stage.pan([7., 0.]);
            let drawn = stage.shows(&[("wide", WIDE)])[0].unwrap();
            let laid = stage.laid();
            let mut made_for = vec![drawn.area];
            stage.held(true);
            for _ in 0..16 {
                stage.zoom(view::Point { x: px(x), y: px(y) }, 0.96);
                let now = stage.shows(&[("wide", WIDE)])[0].unwrap();
                assert_eq!(
                    (stage.laid(), now.at, now.scale),
                    (laid, drawn.at, drawn.scale)
                );
                assert!(stage.sees_within(&now.area));
                if made_for.last() != Some(&now.area) {
                    made_for.push(now.area);
                }
            }
            assert!(made_for.len() < 5, "{made_for:?}");
        }
    }

    /// Frames seen together are no likeness any more at the same step.
    #[test]
    fn of_the_frames_to_be_drawn_anew_under_a_hand_each_step_draws_one() {
        let mut stage = laid();
        let middle = view::Point {
            x: px(60.),
            y: px(70.),
        };
        let far = Area {
            at: [120., 0.],
            size: [10., 10.],
        };
        let frames = [("a", WIDE), ("b", WIDE), ("c", WIDE), ("far", far)];
        let scales = |stage: &mut Stage| -> Vec<Option<f32>> {
            let shown = stage.shows(&frames).into_iter();
            shown.map(|shown| shown.map(|shown| shown.scale)).collect()
        };
        let drawn_anew = |scales: &[Option<f32>], now: f32| {
            scales[..3]
                .iter()
                .filter(|scale| **scale == Some(now))
                .count()
        };
        assert_eq!(scales(&mut stage), [Some(1.), Some(1.), Some(1.), None]);
        stage.held(true);
        stage.zoom(middle, 0.25);
        for step in 1..=4 {
            let scales = scales(&mut stage);
            assert_eq!(drawn_anew(&scales, 0.25), step.min(3));
            assert_eq!(scales[3], Some(0.25), "it came in sight");
        }
        stage.zoom(middle, 1.5);
        assert_eq!(drawn_anew(&scales(&mut stage), 0.25), 3);
        stage.held(false);
        assert_eq!(drawn_anew(&scales(&mut stage), 0.375), 3);
    }

    #[test]
    fn a_ground_moved_far_is_taken_back_once_and_nothing_is_seen_of_it() {
        let mut stage = laid();
        let mut asked = 0;
        for step in 1..=60 {
            let far = step as f32 * 500.;
            asked += usize::from(ground(&mut stage, 10. - ROOM, 20. - ROOM - far));
        }
        assert_eq!(asked, 1);
        assert_eq!(stage.on_canvas([0., 0.]), [0., 30_000.]);
        assert!(!ground(&mut stage, 10. - ROOM, 20. - ROOM));
        assert_eq!(stage.on_canvas([0., 0.]), [0., 30_000.]);
    }
}
