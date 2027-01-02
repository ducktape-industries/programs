//! The frames of a document drawn so far. They go on with the document as it becomes another: only
//! those in which something is not what it was are drawn anew.
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

use super::{Drawing, Pictures};
use crate::document::Document;

pub struct Drawn {
    pub document: Rc<Document>,
    pub pictures: Rc<Pictures>,
    /// None for one there is nothing of to draw.
    pub frames: BTreeMap<String, Option<Drawing>>,
}

impl Drawn {
    pub fn of(document: Rc<Document>, sets_letters: bool) -> Drawn {
        Drawn {
            pictures: Rc::new(Pictures::of(&document.pictures, sets_letters)),
            document,
            frames: BTreeMap::new(),
        }
    }

    pub fn goes_on(mut self, document: Rc<Document>, sets_letters: bool) -> Drawn {
        let was = &self.document;
        // A drawing says itself that some of the document cannot be read.
        let is_read_alike = was.unknown == document.unknown;
        if !is_read_alike || !self.pictures.goes_on(&document.pictures, sets_letters) {
            return Drawn::of(document, sets_letters);
        }
        let others = was.unlike(&document);
        // One put in another frame is no other node for that.
        let scenes = document.scene_ids().iter();
        let stand: HashSet<&String> = scenes.flat_map(|id| document.children(id)).collect();
        self.frames.retain(|frame, drawing| {
            let holds = |id: &str| drawing.as_ref().is_some_and(|drawing| drawing.holds(id));
            stand.contains(frame) && !others.iter().any(|id| id == frame || holds(id))
        });
        Drawn { document, ..self }
    }

    /// The frame `id`, drawn once it is asked for.
    pub fn frame(&mut self, id: &str) -> Option<&Drawing> {
        let Drawn {
            document, pictures, ..
        } = self;
        let drawing = || Drawing::of(document, id, Rc::clone(pictures));
        let frame = self.frames.entry(id.to_owned());
        frame.or_insert_with(drawing).as_ref()
    }

    pub fn drawings(&self) -> impl Iterator<Item = &Drawing> {
        self.frames.values().flatten()
    }
}
