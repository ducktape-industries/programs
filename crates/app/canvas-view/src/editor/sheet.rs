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

use crate::drawing::{Drawing, Pictures};
use crate::stage::Stage;

#[derive(Default)]
pub struct Sheet {
    frames: RefCell<HashMap<Id, Frame>>,
    pictures: Rc<Pictures>,
    /// What no press reaches.
    locked: HashSet<Id>,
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
        }
    }

    /// Takes others' pictures and locks, which are no part of what Grida's editor edits.
    pub fn furnish(&mut self, pictures: Rc<Pictures>, locked: HashSet<Id>) {
        self.pictures = pictures;
        self.locked = locked;
    }

    /// Forgets the frames `damage` reaches. One that was only moved whole is moved.
    pub fn touch(&mut self, document: &WorkingCopy, damage: &ChangeSummary) {
        let frames = self.frames.get_mut();
        for (id, _) in &damage.nodes {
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
                frames.remove(&root_of(document, id));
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

fn root_of(document: &WorkingCopy, id: &Id) -> Id {
    let mut root = id.clone();
    while let Some(Some(parent)) = document.node_parent(&root) {
        root = parent;
    }
    root
}

impl Scene<'_> {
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
        let seen = stage.seen_area();
        let [x, y] = seen.at;
        self.roots_in(&Rectangle::from_xywh(x, y, seen.size[0], seen.size[1]))
    }

    fn is_locked(&self, id: &Id) -> bool {
        let mut at = Some(id.clone());
        while let Some(id) = at {
            if self.sheet.locked.contains(&id) {
                return true;
            }
            at = self.document.node_parent(&id).flatten();
        }
        false
    }
}

/// Whether two boxes meet, one with no width or height among them.
fn meets(a: &Rectangle, b: &Rectangle) -> bool {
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
        match self.document.node_parent(id)? {
            None => self.root_bounds(id),
            Some(_) => self.drawing(&root_of(self.document, id))?.bounds(id),
        }
    }

    fn snap_anchors(&self, moving: &[Id]) -> Vec<Rectangle> {
        let mut seen: HashSet<Id> = moving.iter().cloned().collect();
        let mut anchors = Vec::new();
        for id in moving {
            let Some(parent) = self.document.node_parent(id) else {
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
        self.document.node_parent(id).flatten()
    }

    fn frame_origin(&self, id: &Id) -> Option<[f32; 2]> {
        self.drawing(&root_of(self.document, id))?.origin(id)
    }
}
