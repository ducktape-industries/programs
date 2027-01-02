//! What the paper shows of the board: where the paper lies in the window and how large it is, the
//! camera over the drawing, and what the camera is to show once that size is known.
use crate::scene::{Camera, Scene, between};
use sketch_contract::Area;
use view::design::spacing;
use view::prelude::*;

const MARGIN: f32 = spacing::XL as f32 * 2.;

enum Fit {
    Opening { is_all: bool },
    Whole,
    Area(Area),
}

/// Where the paper lies in the window, how large it is, and how much of its top lies under controls.
#[derive(Default, Clone, Copy, PartialEq)]
pub struct Sheet {
    origin: [f32; 2],
    pub size: [f32; 2],
    covered: f32,
}

impl Sheet {
    pub fn of(bounds: &Bounds<Pixels>) -> Self {
        Self {
            origin: [bounds.origin.x.into(), bounds.origin.y.into()],
            size: [bounds.size.width.into(), bounds.size.height.into()],
            covered: 0.,
        }
    }
    pub fn under(self, controls: Pixels) -> Self {
        Self {
            covered: controls.into(),
            ..self
        }
    }
    pub fn is_sized(&self) -> bool {
        self.size.iter().all(|side| *side > 0.)
    }
}

#[derive(Default)]
pub struct Lens {
    pub camera: Camera,
    pub sheet: Sheet,
    waits: Option<Fit>,
    is_set: bool,
}

impl Lens {
    /// Opens on what has landed of the drawing, `is_all` where nothing more is to come. The camera
    /// is set once: a drawing the paper still shows whole waits for the rest, which could move it.
    pub fn open(&mut self, scene: &Scene, is_all: bool) {
        if !self.is_set {
            self.waits = Some(Fit::Opening { is_all });
            self.settle(scene);
        }
    }
    /// Whether the camera shows what it is to show, so that the drawing can be seen by it.
    pub fn is_set(&self) -> bool {
        self.is_set
    }
    /// Shows `area`, or the whole drawing.
    pub fn fit(&mut self, area: Option<Area>, scene: &Scene) {
        self.waits = Some(area.map_or(Fit::Whole, Fit::Area));
        self.settle(scene);
    }
    /// Takes where the paper lies now, and says whether its size is another.
    pub fn placed(&mut self, sheet: Sheet, scene: &Scene) -> bool {
        let is_another = self.sheet.size != sheet.size;
        self.sheet = sheet;
        self.settle(scene);
        is_another
    }
    fn settle(&mut self, scene: &Scene) {
        let is_sized = self.sheet.is_sized();
        let Some(fit) = self.waits.take_if(|_| is_sized) else {
            return;
        };
        let Sheet { size, covered, .. } = self.sheet;
        let top = MARGIN.max(covered + spacing::SM as f32);
        let whole = |area| Camera::fit(area, size, MARGIN);
        let is_all = !matches!(fit, Fit::Opening { is_all: false });
        let camera = match fit {
            Fit::Opening { .. } => (scene.whole().zip(scene.first()))
                .map(|(area, first)| Camera::open(area, first, is_all, size, [MARGIN, top])),
            Fit::Whole => scene.whole().map(whole),
            Fit::Area(area) => Some(whole(area)),
        };
        self.camera = camera.unwrap_or_default();
        self.is_set = is_all || scene.whole().is_some_and(|area| !self.shows(area));
    }
    /// Moves the paper no further than it takes to see `area`, at the scale it is.
    pub fn brings(&mut self, area: Area) {
        if !self.sheet.is_sized() {
            return;
        }
        let [lo, hi] = [area.origin, area.corner()].map(|corner| self.camera.screen(corner));
        for i in 0..2 {
            let past = (hi[i] + MARGIN - self.sheet.size[i]).max(0.);
            let short = (MARGIN - lo[i] + past).max(0.);
            self.camera.pan[i] += short - past;
        }
    }
    pub fn zoom(&mut self, factor: f32) {
        self.camera
            .zoom(self.sheet.size.map(|side| side / 2.), factor);
    }
    pub fn view(&self) -> Area {
        between(
            self.camera.paper([0.; 2]),
            self.camera.paper(self.sheet.size),
        )
    }
    pub fn shows(&self, area: Area) -> bool {
        let corners = [area.origin, area.corner()].map(|corner| self.camera.screen(corner));
        let is_inside = corners.iter().all(|corner| {
            let sides = corner.iter().zip(self.sheet.size);
            sides
                .into_iter()
                .all(|(at, side)| (0. ..=side).contains(at))
        });
        is_inside | !self.sheet.is_sized()
    }
    pub fn tolerance(&self) -> i32 {
        (spacing::SM as f32 / self.camera.scale).ceil() as i32
    }
    pub fn local(&self, at: view::Point<Pixels>) -> [f32; 2] {
        [
            f32::from(at.x) - self.sheet.origin[0],
            f32::from(at.y) - self.sheet.origin[1],
        ]
    }
}
