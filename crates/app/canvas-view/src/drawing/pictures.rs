//! The pictures a canvas's nodes show, each made of the bytes its file has as it is first asked for.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use grida::cg::types::ResourceRef;
use view::Image;
use view::file_preview::{Shows, drawn_format};

use crate::document::{Document, Picture};
use canvas_document::file::picture_named;

#[derive(Default)]
pub struct Pictures {
    kept: BTreeMap<String, Picture>,
    made: RefCell<BTreeMap<String, Option<Arc<Image>>>>,
}

impl Pictures {
    pub fn of(document: &Document) -> Pictures {
        Pictures {
            kept: document.pictures.clone(),
            ..Pictures::default()
        }
    }

    /// The picture a node is painted with.
    pub fn get(&self, image: &ResourceRef) -> Option<Arc<Image>> {
        let name = picture_named(image);
        if let Some(made) = self.made.borrow().get(name) {
            return made.clone();
        }
        let picture = self.make(name);
        let made = picture.clone();
        self.made.borrow_mut().insert(name.to_owned(), made);
        picture
    }

    fn make(&self, name: &str) -> Option<Arc<Image>> {
        let bytes = &self.kept.get(name)?.bytes;
        let format = drawn_format(bytes, Shows { svg: true })?;
        Some(Arc::new(Image::from_bytes(format, bytes.to_vec())))
    }
}
