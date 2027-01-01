//! The pictures a canvas's nodes show, each made of the bytes its file has as it is first asked for.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use grida::cg::types::ResourceRef;
use view::Image;
use view::file_preview::{Shows, drawn_format};

use crate::document::{self, Picture};
use canvas_document::file::picture_named;

#[derive(Default)]
pub struct Pictures {
    kept: RefCell<BTreeMap<String, Picture>>,
    made: RefCell<BTreeMap<String, Option<Arc<Image>>>>,
}

impl Pictures {
    pub fn of(pictures: &document::Pictures) -> Pictures {
        Pictures {
            kept: RefCell::new(pictures.clone()),
            ..Pictures::default()
        }
    }

    /// Takes `pictures` in the place of those there were, and says whether it did: not where one
    /// that was asked for is another among them. Each drawing keeps the pictures it was made with,
    /// so what shows that one has to be drawn anew, with others.
    pub fn goes_on(&self, pictures: &document::Pictures) -> bool {
        let is_shown_alike = {
            let (kept, made) = (self.kept.borrow(), self.made.borrow());
            made.keys().all(|name| kept.get(name) == pictures.get(name))
        };
        if is_shown_alike {
            self.kept.replace(pictures.clone());
        }
        is_shown_alike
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
        let kept = self.kept.borrow();
        let bytes = &kept.get(name)?.bytes;
        let format = drawn_format(bytes, Shows { svg: true })?;
        Some(Arc::new(Image::from_bytes(format, bytes.to_vec())))
    }
}
