//! The paper a canvas is drawn on: the frames the camera sees, read and drawn as they come into
//! sight, and the hands that move the camera. Under the paper lies its ground, which scrolls both
//! ways with room to spare. So a gesture that begins on the canvas is the ground's as any scroller's
//! is, and moves nothing the canvas stands in, such as a page of text, and one that came from there
//! goes on there. What it moves the ground by, the camera is moved by.
use std::collections::BTreeSet;

use super::*;
use crate::drawing::{Beneath, LeftOut, color, posed};
use crate::stage::{ROOM, Shown};
use grida::cg::CGColor;
use grida::math2::rect::Rectangle;
use view::TouchPhase;
use view::methods::ClockTicks;
use view::motion::Pose;

const GROUND: &str = "canvas/ground";

/// How far the ground goes past the paper, whose edge cuts the bars of it off.
const PAST: Pixels = px(24.);

impl Canvas {
    /// Shows the frames as the document has them now, and lays out anew those in which something is
    /// another than it was. What a hand moved the camera to stays in sight.
    pub fn lay_out(&mut self, cx: &mut Context<Self>) {
        self.areas.clear();
        let document = self.on_screen().and_then(Store::document).cloned();
        self.drawn = document.map(|document| match self.drawn.take() {
            Some(drawn) => drawn.goes_on(document, self.sets_letters),
            None => Drawn::of(document, self.sets_letters),
        });
        let goes_to = self.areas_with_the_frame(cx.touch());
        if !self.stage.is_moved() {
            self.stage.go_to(goes_to);
        }
        self.looks(cx);
    }

    /// Asks the app whether it sets the letters of a picture, and draws everything anew where it
    /// does.
    pub fn learns_who_sets_letters(&self, cx: &mut Context<Self>) {
        let hosted = cx.host().hosted();
        cx.spawn(async move |view, cx| {
            let is_told = hosted.await.map(|hosted| hosted.level);
            if is_told < Some(view::wire::SVG_LETTERS_LEVEL) {
                return;
            }
            _ = view.update(cx, |view, cx| {
                view.sets_letters = true;
                view.shelf.draws_covers_anew();
                if let Some(desk) = &mut view.desk {
                    desk.sets_letters(true);
                }
                view.lay_out(cx);
            });
        })
        .detach();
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
        self.leads_to_what_is_talked_about();
        let frames = self.files.get(&self.path)?.store.frames();
        let drawn = self.drawn.as_mut()?;
        // A text standing by itself is as long as its words, so it is read to know its place.
        let mut area = |id: &str| {
            let says = drawn.document.frame_area(id);
            says.or_else(|| drawn.frame(id)?.area())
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

    /// Reads the frames that came into sight. Whatever moves the camera or changes the frames ends
    /// here.
    fn looks(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if self.desk.is_some() {
            return;
        }
        self.reads_what_is_seen();
    }

    fn reads_what_is_seen(&mut self) {
        let Some(drawn) = &mut self.drawn else {
            return;
        };
        for (id, area) in &self.areas {
            if self.stage.seen(*area).is_some() {
                drawn.frame(id);
            }
        }
    }

    pub fn paper(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let drawn = |id: &str| self.drawn.as_ref()?.frames.get(id);
        // Under a finger each frame is a screen by itself, which lies on no other.
        let is_laid_out = !cx.touch();
        let ground = self.ground().filter(|_| is_laid_out);
        let frames: Vec<_> = (self.areas.iter())
            .filter_map(|(id, area)| Some((id.as_str(), *area, drawn(id)?.as_ref()?)))
            .collect();
        let areas: Vec<_> = frames.iter().map(|(id, area, _)| (*id, *area)).collect();
        let stands_as = self.stage.shows(&areas);
        let mut shown = Vec::new();
        let mut before: Vec<&Drawing> = Vec::new();
        let mut left_out = BTreeSet::new();
        for ((id, _, drawing), stands_as) in frames.into_iter().zip(stands_as) {
            if let Some(stands_as) = stands_as {
                let beneath = drawing.lies_on(ground, before.iter().copied());
                left_out.extend(drawing.left_out(&beneath));
                shown.push(stands(id, drawing, stands_as, None, beneath));
            }
            if is_laid_out {
                before.push(drawing);
            }
        }
        let is_unread = self.areas.iter().any(|(id, area)| {
            drawn(id).is_some_and(Option::is_none) && self.stage.seen(*area).is_some()
        });
        left_out.extend(is_unread.then_some(LeftOut::Unread));
        let left_out = shown_without(left_out, cx.global::<Theme>());
        let talked_over = self.talked_over(cx);
        let paper = self.under_the_hand("canvas/paper", shown, cx);
        let paper = self
            .takes_hold(paper, cx)
            .children(talked_over)
            .children(left_out)
            .when_some(ground, |paper, ground| paper.bg(color(ground)));
        let is_edited_here = is_laid_out & !self.in_place & self.can_be_edited();
        match is_edited_here {
            true => self.takes_files(paper, cx).into_any_element(),
            false => paper.into_any_element(),
        }
    }

    /// The colour of the scene the paper shows.
    fn ground(&self) -> Option<CGColor> {
        let store = &self.files.get(&self.path)?.store;
        let (first, _) = self.areas.first()?;
        let frame = store.frames().iter().find(|frame| frame.id == *first)?;
        store.document()?.scenes.get(&frame.scene)?.ground
    }

    /// A paper with `shown` on it, each as it stands in what is drawn ([`stands`]), that two
    /// fingers zoom, and a wheel or one finger moves. It says where it lies before its ground does,
    /// which is told from there.
    pub fn under_the_hand(
        &self,
        id: &'static str,
        shown: Vec<Stateful<Div>>,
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
            .child(self.seen_through(shown))
            .on_pinch(cx.listener(|view: &mut Self, event: &PinchEvent, _, cx| {
                view.turning = None;
                view.stage.held(!is_over(event.phase));
                view.stage.zoom(event.position, 1. + event.delta);
                view.looks(cx);
            }))
            // Two fingers may leave the glass past the paper's edge.
            .when(self.stage.is_held(), |paper| {
                paper.capture_pinch(cx.listener(|view: &mut Self, event: &PinchEvent, _, cx| {
                    if is_over(event.phase) {
                        view.lets_go(cx);
                    }
                }))
            })
            .on_scroll_wheel(cx.listener(Self::wheeled))
    }

    /// All that is seen, where the camera has it and as large. It is posed at rest too, for the app
    /// draws all that is in a box anew that is posed only now, as a hand begins to zoom.
    fn seen_through(&self, shown: Vec<Stateful<Div>>) -> Div {
        let (by, stretch) = self.stage.moved();
        let pose = posed(Pose {
            scale: Some(stretch),
            translate: Some(by),
            ..Default::default()
        });
        let seen = div().id("canvas/shown").size_0().children(shown);
        put_at(self.stage.laid().pan, seen.motion(pose)).size_0()
    }

    fn lets_go(&mut self, cx: &mut Context<Self>) {
        self.turning = None;
        self.stage.held(false);
        cx.notify();
    }

    /// With the key of the shortcuts held, a wheel zooms. Any other turn of it is the ground's. One
    /// that fingers turn says when they lie down on it and leave it. One with notches never does, nor
    /// does any in a browser, so such a one is done once it stands still.
    fn wheeled(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let zooms = window.secondary_held(event.modifiers) || event.modifiers.control;
        self.stage.wheeled(zooms);
        match event.touch_phase {
            TouchPhase::Started if zooms => {
                self.turning = None;
                self.stage.held(true);
            }
            TouchPhase::Moved if zooms => self.turns(cx),
            phase if is_over(phase) && self.stage.is_held() => self.lets_go(cx),
            _ => (),
        }
        if zooms {
            let delta = event.delta.pixel_delta(window.rem_size());
            self.stage.wheel_zoom(event.position, f32::from(delta.y));
            self.looks(cx);
        }
    }
}

/// How long a wheel that zooms has to stand still to be done, in milliseconds: longer than from one
/// notch to the next of one that is being turned.
const STILL: i64 = 200;

impl Canvas {
    /// Takes another turn of a wheel that zooms, unless fingers turn it, who say when they are done.
    fn turns(&mut self, cx: &mut Context<Self>) {
        if self.stage.is_held() && self.turning.is_none() {
            return;
        }
        self.stage.held(true);
        let mut clock = cx.host().subscribe::<ClockTicks>(STILL);
        self.turning = Some(cx.spawn(async move |view, cx| {
            // With no clock there is no telling when it is done, so it is at once.
            let _still = clock.next().await;
            let _gone = view.update(cx, |view, cx| view.lets_go(cx));
        }));
    }
}

fn is_over(phase: TouchPhase) -> bool {
    matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled)
}

/// A line on the paper that says what is `left_out` of the frames on it, and nothing where that is
/// nothing.
pub fn shown_without(left_out: BTreeSet<LeftOut>, theme: &Theme) -> Option<Stateful<Div>> {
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

/// A frame as `shown` has it, without the text `hides` names and on `beneath`, in a box with the
/// frame's name: boxes with none are told apart by their order, so each frame that came in sight or
/// left it would have every frame after it sent and drawn again.
pub fn stands(
    id: &str,
    drawing: &Drawing,
    shown: Shown,
    hides: Option<String>,
    beneath: Beneath,
) -> Stateful<Div> {
    let place = ElementId::Name(format!("canvas/place:{id}").into());
    let frame = shown_at(id, drawing, shown.scale, hides, Some(shown.area), beneath);
    let place = put_at(shown.at, frame).size_0().id(place);
    place.when(shown.stretch != 1., |place| {
        place.motion(posed(Pose {
            scale: Some(shown.stretch),
            ..Default::default()
        }))
    })
}

/// A frame as it looks at `scale`, without the text `hides` names, where `seen` of the canvas is
/// seen, if not all that is shown is, and it lies on `beneath`. It is drawn again only as one of
/// these is another to it.
pub fn shown_at(
    id: &str,
    drawing: &Drawing,
    scale: f32,
    hides: Option<String>,
    seen: Option<Rectangle>,
    beneath: Beneath,
) -> Memo {
    let seen = seen.and_then(|seen| drawing.seen(seen));
    let part = seen.map(|seen| [seen.x, seen.y, seen.width, seen.height].map(f32::to_bits));
    let lies_on = beneath.key();
    let deps = (drawing.key(), scale.to_bits(), hides.clone(), part, lies_on);
    let drawn = drawing.clone();
    let id = ElementId::Name(format!("canvas/frame:{id}").into());
    memo(id.clone(), deps, move |_: &mut Window, _: &mut App| {
        let drawn = drawn.paint(scale, hides.as_deref(), seen, &beneath);
        drawn.id(id.clone())
    })
}
