//! The pictures a canvas's nodes show, each made of what the document keeps of it as it is first
//! asked for.
use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value};
use view::{Image, ImageFormat};

use crate::document::{Document, Node};

#[derive(Default)]
pub struct Pictures {
    meta: Option<Node>,
    images: OnceCell<Map<String, Value>>,
    made: RefCell<BTreeMap<String, Option<Arc<Image>>>>,
}

impl Pictures {
    pub fn of(document: &Document) -> Pictures {
        Pictures {
            meta: document.meta().cloned(),
            ..Pictures::default()
        }
    }

    /// The picture a node calls by `source`: the whole of it as a `data:` address, or the name the
    /// document keeps it by.
    pub fn get(&self, source: &str) -> Option<Arc<Image>> {
        if let Some(made) = self.made.borrow().get(source) {
            return made.clone();
        }
        let picture = self.make(source);
        let made = picture.clone();
        self.made.borrow_mut().insert(source.to_owned(), made);
        picture
    }

    fn make(&self, source: &str) -> Option<Arc<Image>> {
        let written = match source.strip_prefix("res://images/") {
            Some(name) => {
                let images = self.images.get_or_init(|| {
                    let read = self.meta.as_ref().map(Document::images_in);
                    read.unwrap_or_default()
                });
                images.get(name)?.get("url")?.as_str()?
            }
            None => source,
        };
        let (kind, bytes) = written.strip_prefix("data:")?.split_once(";base64,")?;
        let format = ImageFormat::from_mime_type(kind)?;
        let bytes = STANDARD.decode(bytes).ok()?;
        Some(Arc::new(Image::from_bytes(format, bytes)))
    }
}
