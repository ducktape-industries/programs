//! The paper a canvas is drawn on: the frames the camera sees, read and drawn as they come into
//! sight, and the hands that move the camera. Under the paper lies its ground, which scrolls both
//! ways with room to spare. So a gesture that begins on the canvas is the ground's as any scroller's
//! is, and moves nothing the canvas stands in, such as a page of text, and one that came from there
//! goes on there. What it moves the ground by, the camera is moved by.
use std::cell::RefCell;
use std::collections::BTreeSet;

use super::*;
use crate::document::Links;
use crate::drawing::read::{self, Lost};
use crate::drawing::{LeftOut, Pictures, color};
use crate::stage::ROOM;
use grida::cg::CGColor;

const GROUND: &str = "canvas/ground";

/// How far the ground goes past the paper, whose edge cuts the bars of it off.
const PAST: Pixels = px(24.);

/// What the frames of one document are read with.
#[derive(Default)]
pub struct Reading {
    links: Links,
    pub pictures: Rc<Pictures>,
    /// The nodes met that could not be read, to be told of.
    lost: RefCell<Vec<Lost>>,
}

impl Canvas {
    /// Lays the frames out anew, as the document has them now. What a hand moved the camera to stays
    /// in sight.
    pub fn lay_out(&mut self, cx: &mut Context<Self>) {
        self.drawings.clear();
        self.areas.clear();
        self.reading = self.on_screen().and_then(Store::document).map(|document| {
            let pictures = Rc::new(Pictures::of(document));
            let links = document.links();
            Reading {
                links,
                pictures,
                lost: RefCell::default(),
            }
        });
        let goes_to = self.areas_with_the_frame(cx.touch());
        if !self.stage.is_moved() {
            self.stage.go_to(goes_to);
        }
        self.looks(cx);
    }

    pub fn goes_to_the_frame(&mut self, cx: &mut Context<Self>) {
        self.stage.margin(!self.in_place);
        let goes_to = self.areas_with_the_frame(cx.touch());
        self.stage.go_to(goes_to);
        self.looks(cx);
    }

    /// Takes where the frames stand of the scene the one asked for is in, or of the first scene, and
    /// answers where that one stands, or all of them. Under a finger a canvas is read as its
    /// screens: the one asked for by itself, or all of them one under the other.
    fn areas_with_the_frame(&mut self, by_finger: bool) -> Option<Area> {
        let store = &self.files.get(&self.path)?.store;
        let document = store.document()?;
        let reading = self.reading.as_ref()?;
        let frames = store.frames();
        // A text standing by itself is as long as its words, so it is read to know its place.
        let drawings = &mut self.drawings;
        let mut area = |id: &str| {
            document.frame_area(id).or_else(|| {
                let drawing = drawings
                    .entry(id.to_owned())
                    .or_insert_with(|| reading.drawing(document, id));
                drawing.as_ref()?.area()
            })
        };
        let wanted = (self.frame.as_ref()).and_then(|id| frames.iter().find(|f| f.id == *id));
        let scene = wanted.or(frames.first()).map(|frame| frame.scene.as_str());
        let in_scene = frames
            .iter()
            .filter(|frame| Some(frame.scene.as_str()) == scene);
        let mut areas: Vec<(String, Area)> = in_scene
            .filter_map(|frame| Some((frame.id.clone(), area(&frame.id)?)))
            .collect();
        if by_finger {
            match wanted {
                Some(frame) => areas.retain(|(id, _)| *id == frame.id),
                None => stage::stack(&mut areas),
            }
        }
        self.stage.reads_down(by_finger && wanted.is_none());
        let area = match wanted {
            Some(frame) => {
                let area = areas.iter().find(|(id, _)| *id == frame.id);
                area.map(|(_, area)| *area)
            }
            None => (areas.iter().map(|(_, area)| *area)).reduce(Area::with),
        };
        self.areas = areas;
        area
    }

    /// Reads the frames that came into sight, and leaves word in the host's log of what this canvas
    /// has and is not shown with. Whatever moves the camera or changes the frames ends here.
    fn looks(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if self.desk.is_some() {
            return;
        }
        self.reads_what_is_seen();
        let lost = self.reading.as_ref().map(|reading| reading.lost.take());
        let lost = lost.unwrap_or_default();
        if let Some(Lost { name, why }) = lost.first() {
            let (path, count) = (&self.path, lost.len());
            cx.host().log(format!(
                "{path}: {count} nodes not read, the first of them {name}: {why}"
            ));
        }
    }

    fn reads_what_is_seen(&mut self) {
        let held = self.files.get(&self.path);
        let document = held.and_then(|held| held.store.document());
        let (Some(document), Some(reading)) = (document, &self.reading) else {
            return;
        };
        for (id, area) in &self.areas {
            let is_new = !self.drawings.contains_key(id);
            if is_new && self.stage.seen(*area).is_some() {
                let drawing = reading.drawing(document, id);
                self.drawings.insert(id.clone(), drawing);
            }
        }
    }

    pub fn paper(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let scale = self.stage.scale();
        let shown = self.areas.iter().filter_map(|(id, area)| {
            let drawing = self.drawings.get(id)?.as_ref()?;
            let at = self.stage.seen(*area)?;
            Some(put_at(at, shown_at(id, drawing, scale, None)))
        });
        let shown = shown.collect();
        let seen = self
            .areas
            .iter()
            .filter(|(_, area)| self.stage.seen(*area).is_some());
        let drawings = seen.filter_map(|(id, _)| self.drawings.get(id));
        let left_out = shown_without(drawings.map(Option::as_ref), cx.global::<Theme>());
        self.under_the_hand("canvas/paper", shown, cx)
            .children(left_out)
            .when_some(self.ground().filter(|_| !cx.touch()), |paper, ground| {
                paper.bg(color(ground))
            })
            .into_any_element()
    }

    /// The colour of the scene the paper shows.
    fn ground(&self) -> Option<CGColor> {
        let store = &self.files.get(&self.path)?.store;
        let (first, _) = self.areas.first()?;
        let frame = store.frames().iter().find(|frame| frame.id == *first)?;
        read::background(store.document()?, &frame.scene)
    }

    /// A paper with `shown` on it that two fingers zoom, and a wheel or one finger moves. It says
    /// where it lies before its ground does, which is told from there.
    pub fn under_the_hand(
        &self,
        id: &'static str,
        shown: Vec<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let placed = cx.listener(|view: &mut Self, bounds: &Bounds<Pixels>, _, cx| {
            if view.stage.placed(bounds) {
                view.looks(cx);
            }
        });
        let grounded = cx.listener(|view: &mut Self, bounds: &Bounds<Pixels>, _, cx| {
            let before = view.stage.camera();
            if view.stage.grounded(bounds) {
                let rest = px(-ROOM);
                view.scrolled.set_offset(view::Point { x: rest, y: rest });
            }
            if view.stage.camera() != before {
                view.looks(cx);
            }
        });
        let lies = view::sensor("canvas/paper-bounds", div().size_full());
        let lies = lies.absolute().inset_0().on_bounds(placed);
        // The sensor is a box of its own around its child, and a scroller's room is its direct
        // child's: sized here, the ground has room sideways as well as up and down.
        let whole = view::sensor("canvas/ground-bounds", div().size_full());
        let whole = whole.w(px(ROOM * 2.)).h(px(ROOM * 2.));
        let mut ground = div()
            .id(GROUND)
            .absolute()
            .top_0()
            .left_0()
            .right(-PAST)
            .bottom(-PAST)
            .overflow_scroll()
            .track_scroll(&self.scrolled);
        ground.style().allow_concurrent_scroll = Some(true);
        div()
            .id(id)
            .relative()
            .size_full()
            .overflow_hidden()
            .child(lies)
            .child(ground.child(whole.on_bounds(grounded)))
            .children(shown)
            .on_pinch(cx.listener(|view: &mut Self, event: &PinchEvent, _, cx| {
                view.stage.zoom(event.position, 1. + event.delta);
                view.looks(cx);
            }))
            .on_scroll_wheel(cx.listener(Self::wheeled))
    }

    /// With the key of the shortcuts held, a wheel zooms. Any other turn of it is the ground's.
    fn wheeled(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let zooms = window.secondary_held(event.modifiers) || event.modifiers.control;
        self.stage.wheeled(zooms);
        if zooms {
            let delta = event.delta.pixel_delta(window.rem_size());
            self.stage.wheel_zoom(event.position, f32::from(delta.y));
            self.looks(cx);
        }
    }
}

impl Reading {
    fn drawing(&self, document: &Document, id: &str) -> Option<Drawing> {
        let pictures = Rc::clone(&self.pictures);
        Drawing::of(
            document,
            &self.links,
            id,
            pictures,
            &mut self.lost.borrow_mut(),
        )
    }
}

/// A line on the paper that says what these frames are shown without, and nothing where that is
/// nothing. A frame that is none was not read at all.
pub fn shown_without<'a>(
    drawings: impl Iterator<Item = Option<&'a Drawing>>,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let mut left_out = BTreeSet::new();
    for drawing in drawings {
        match drawing {
            Some(drawing) => left_out.extend(drawing.left_out()),
            None => left_out.extend([LeftOut::Unread]),
        }
    }
    if left_out.is_empty() {
        return None;
    }
    let names: Vec<&str> = left_out.into_iter().map(LeftOut::name).collect();
    let said = say!(shown_without, what = names.join(", "));
    let line = design::quiet(said, theme)
        .id("canvas/left-out")
        .absolute()
        .top(design::space::XL)
        .left(design::space::XL)
        .px(design::space::SM)
        .py(design::space::XS)
        .bg(theme.background);
    Some(line)
}

/// `shown` with its left and top edge at `at` of the paper.
pub fn put_at(at: [f32; 2], shown: impl IntoElement) -> Div {
    let place = div().absolute().left(px(at[0])).top(px(at[1]));
    place.child(shown)
}

/// A frame as it looks at `scale`, without the text `hides` names, drawn again only as one of these
/// is another.
pub fn shown_at(id: &str, drawing: &Drawing, scale: f32, hides: Option<String>) -> Memo {
    let deps = (drawing.key(), scale.to_bits(), hides.clone());
    let drawn = drawing.clone();
    let id = ElementId::Name(format!("canvas/frame:{id}").into());
    memo(id.clone(), deps, move |_: &mut Window, _: &mut App| {
        drawn.paint(scale, hides.as_deref()).id(id.clone())
    })
}
