//! The scene as Grida's editor asks of it: what lies under a point, where a node stands and what it
//! may snap to. What stands on the canvas alone is laid out alone, and only once it is seen or
//! something is asked of it, so an edit lays out no more than the frame it is in.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use grida::math2::rect::Rectangle;
use grida::math2::transform::AffineTransform;
use grida_editor::document::{ChangeSummary, Id, WorkingCopy};
use grida_editor::hud::{HudScene, SelectionShape};
use grida_editor::interpret::InterpretScene;

use crate::document;
use crate::drawing::{Drawing, Pictures};
use crate::stage::Stage;

#[derive(Default)]
pub struct Sheet {
    frames: RefCell<HashMap<Id, Frame>>,
    pictures: Rc<Pictures>,
    /// What no press reaches.
    locked: HashSet<Id>,
    /// What each node asked about so far stands in, and those beside it: to tell it of one, Grida's
    /// editor goes through all there are, and a drag asks of everything there is to snap to.
    parents: RefCell<HashMap<Id, Option<Id>>>,
}

/// A frame laid out, and where it stood and how it was turned then.
struct Frame {
    drawing: Option<Drawing>,
    at: Option<(f32, f32)>,
    turn: Option<f32>,
}

/// A sheet beside the document it is of.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub sheet: &'a Sheet,
    pub document: &'a WorkingCopy,
}

impl Frame {
    fn of(document: &WorkingCopy, id: &Id, drawing: Option<Drawing>) -> Frame {
        Frame {
            drawing,
            at: document.node_position(id),
            turn: document.node_rotation(id),
        }
    }
}

impl Sheet {
    /// Begins with the frames `drawn` already.
    pub fn new(
        document: &WorkingCopy,
        drawn: impl IntoIterator<Item = (Id, Option<Drawing>)>,
        pictures: Rc<Pictures>,
        locked: HashSet<Id>,
    ) -> Sheet {
        let frames = drawn.into_iter().map(|(id, drawing)| {
            let frame = Frame::of(document, &id, drawing);
            (id, frame)
        });
        Sheet {
            frames: RefCell::new(frames.collect()),
            pictures,
            locked,
            parents: RefCell::default(),
        }
    }

    /// The frames laid out so far as they stand now, and the pictures they are drawn with.
    pub fn drawn(self) -> (impl Iterator<Item = (Id, Option<Drawing>)>, Rc<Pictures>) {
        let frames = self.frames.into_inner().into_iter();
        let frames = frames.map(|(id, frame)| (id, frame.drawing));
        (frames, self.pictures)
    }

    /// Takes others' pictures and locks, which are no part of what Grida's editor edits. Where a
    /// picture shown already is another now, every frame is laid out anew.
    pub fn furnish(&mut self, pictures: &document::Pictures, locked: HashSet<Id>) {
        self.takes(pictures, self.pictures.sets_letters);
        self.locked = locked;
    }

    /// Goes on with `pictures`, in an app that sets the letters of its own or not.
    pub fn takes(&mut self, pictures: &document::Pictures, sets_letters: bool) {
        if !self.pictures.goes_on(pictures, sets_letters) {
            self.pictures = Rc::new(Pictures::of(pictures, sets_letters));
            self.frames.get_mut().clear();
        }
    }

    /// Forgets the frames `damage` reaches. One that was only moved whole is moved.
    pub fn touch(&mut self, document: &WorkingCopy, damage: &ChangeSummary) {
        if damage.structural {
            self.parents.get_mut().clear();
        }
        for (id, _) in &damage.nodes {
            let frames = self.frames.get_mut();
            let is_moved = !damage.structural
                && frames.get_mut(id).is_some_and(|frame| {
                    let is_alone = damage.nodes.iter().all(|(other, _)| {
                        let drawing = frame.drawing.as_ref();
                        other == id || !drawing.is_some_and(|drawing| drawing.holds(other))
                    });
                    is_alone && frame.follows(document, id)
                });
            if !is_moved {
                frames.retain(|root, frame| {
                    let drawing = frame.drawing.as_ref();
                    root != id && !drawing.is_some_and(|drawing| drawing.holds(id))
                });
                let sheet = &*self;
                let root = Scene { sheet, document }.root(id);
                self.frames.get_mut().remove(&root);
            }
        }
    }
}

impl Frame {
    /// Goes where the document has the frame now, if nothing else of it is another.
    fn follows(&mut self, document: &WorkingCopy, id: &Id) -> bool {
        let (Some(was), Some(is)) = (self.at, document.node_position(id)) else {
            return false;
        };
        let Some(drawing) = &self.drawing else {
            return false;
        };
        let is_the_same = self.turn == document.node_rotation(id) && {
            let now = document.node_size(id);
            let laid = drawing.area().map(|area| (area.size[0], area.size[1]));
            now.is_none() || now == laid
        };
        if !is_the_same || was == is {
            return false;
        }
        self.drawing = Some(drawing.moved([is.0 - was.0, is.1 - was.1]));
        self.at = Some(is);
        true
    }
}

impl Scene<'_> {
    /// What a node stands in, where it is there: none for one on the canvas alone.
    fn stands_in(&self, id: &Id) -> Option<Option<Id>> {
        if let Some(parent) = self.sheet.parents.borrow().get(id) {
            return Some(parent.clone());
        }
        let parent = self.document.node_parent(id)?;
        let beside = self.document.children(parent.as_ref()).into_iter();
        let beside = beside.map(|child| (child, parent.clone()));
        self.sheet.parents.borrow_mut().extend(beside);
        Some(parent)
    }

    fn root(&self, id: &Id) -> Id {
        let mut root = id.clone();
        while let Some(Some(parent)) = self.stands_in(&root) {
            root = parent;
        }
        root
    }

    pub fn drawing(&self, root: &Id) -> Option<Drawing> {
        if let Some(frame) = self.sheet.frames.borrow().get(root) {
            return frame.drawing.clone();
        }
        let fragment = self.document.capture(root);
        let pictures = &self.sheet.pictures;
        let drawing =
            fragment.and_then(|fragment| Drawing::of_fragment(&fragment, Rc::clone(pictures)));
        let frame = Frame::of(self.document, root, drawing.clone());
        self.sheet.frames.borrow_mut().insert(root.clone(), frame);
        drawing
    }

    /// Where a top-level node stands, without laying it out where it says so itself.
    pub fn root_bounds(&self, root: &Id) -> Option<Rectangle> {
        let is_turned = self.document.node_rotation(root).unwrap_or_default() != 0.;
        let says = self.document.node_position(root);
        let says = says.zip(self.document.node_size(root));
        match says.filter(|_| !is_turned) {
            Some(((x, y), (width, height))) => Some(Rectangle {
                x,
                y,
                width,
                height,
            }),
            None => {
                let area = self.drawing(root)?.area()?;
                Some(Rectangle {
                    x: area.at[0],
                    y: area.at[1],
                    width: area.size[0],
                    height: area.size[1],
                })
            }
        }
    }

    /// The top-level nodes any part of `area` lies on, the lowest first.
    pub fn roots_in(&self, area: &Rectangle) -> Vec<Id> {
        let roots = self.document.children(None).into_iter();
        roots
            .filter(|root| {
                let bounds = self.root_bounds(root);
                bounds.is_some_and(|bounds| meets(&bounds, area))
            })
            .collect()
    }

    /// The top-level nodes in sight, the lowest first.
    pub fn roots_seen(&self, stage: &Stage) -> Vec<Id> {
        self.roots_in(&stage.seen_box())
    }

    fn is_locked(&self, id: &Id) -> bool {
        let mut at = Some(id.clone());
        while let Some(id) = at {
            if self.sheet.locked.contains(&id) {
                return true;
            }
            at = self.stands_in(&id).flatten();
        }
        false
    }
}

/// Whether two boxes meet, one with no width or height among them.
pub fn meets(a: &Rectangle, b: &Rectangle) -> bool {
    a.x <= b.x + b.width && b.x <= a.x + a.width && a.y <= b.y + b.height && b.y <= a.y + a.height
}

impl HudScene for Scene<'_> {
    fn pick(&self, point: [f32; 2]) -> Option<Id> {
        self.hit_chain(point).into_iter().next()
    }

    fn shape_of(&self, id: &Id) -> Option<SelectionShape> {
        let bounds = self.world_bounds(id)?;
        let turn = self.document.node_rotation(id).unwrap_or_default();
        if turn.abs() < 1e-4 {
            return Some(SelectionShape::Rect(bounds));
        }
        let size = self.document.node_size(id);
        let (width, height) = size.unwrap_or((bounds.width, bounds.height));
        // The box round a node turned about its middle has the same middle.
        let middle = bounds.center();
        let (sin, cos) = turn.sin_cos();
        let x = middle[0] - (cos * width - sin * height) / 2.;
        let y = middle[1] - (sin * width + cos * height) / 2.;
        Some(SelectionShape::Transformed {
            local: Rectangle::from_xywh(0., 0., width, height),
            matrix: AffineTransform::from_acebdf(cos, -sin, x, sin, cos, y),
        })
    }
}

impl InterpretScene for Scene<'_> {
    fn nodes_in_rect(&self, area: &Rectangle) -> Vec<Id> {
        let roots = self.roots_in(area).into_iter();
        let drawings = roots.filter_map(|root| self.drawing(&root));
        drawings
            .flat_map(|drawing| drawing.within(*area))
            .filter(|id| !self.is_locked(id))
            .collect()
    }

    fn world_bounds(&self, id: &Id) -> Option<Rectangle> {
        match self.stands_in(id)? {
            None => self.root_bounds(id),
            Some(_) => self.drawing(&self.root(id))?.bounds(id),
        }
    }

    fn snap_anchors(&self, moving: &[Id]) -> Vec<Rectangle> {
        let mut seen: HashSet<Id> = moving.iter().cloned().collect();
        let mut anchors = Vec::new();
        for id in moving {
            let Some(parent) = self.stands_in(id) else {
                continue;
            };
            let siblings = self.document.children(parent.as_ref());
            for id in siblings.into_iter().chain(parent) {
                if seen.insert(id.clone()) {
                    anchors.extend(self.world_bounds(&id));
                }
            }
        }
        anchors
    }

    fn guide_anchors(&self) -> Vec<Rectangle> {
        let roots = self.document.children(None);
        roots.iter().filter_map(|id| self.root_bounds(id)).collect()
    }

    fn hit_chain(&self, point: [f32; 2]) -> Vec<Id> {
        let point_alone = Rectangle::from_xywh(point[0], point[1], 0., 0.);
        let roots = self.roots_in(&point_alone).into_iter().rev();
        let drawings = roots.filter_map(|root| self.drawing(&root));
        drawings
            .flat_map(|drawing| drawing.hits(point))
            .filter(|id| !self.is_locked(id))
            .collect()
    }

    fn parent_of(&self, id: &Id) -> Option<Id> {
        self.stands_in(id).flatten()
    }

    fn frame_origin(&self, id: &Id) -> Option<[f32; 2]> {
        self.drawing(&self.root(id))?.origin(id)
    }
}

#[cfg(test)]
mod tests;
