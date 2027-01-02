//! The pictures a canvas's nodes show, each made of the bytes its file has as it is first asked for.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use grida::cg::fe::FeLiquidGlass;
use grida::cg::types::ResourceRef;
use grida::math2::transform::AffineTransform;
use view::Image;
use view::file_preview::{Shows, drawn_format};

use super::paint::{Lens, Part, Print, Sight, Written, lens};
use crate::document::{self, Picture};
use canvas_document::file::picture_named;

#[derive(Default)]
pub struct Pictures {
    kept: RefCell<BTreeMap<String, Picture>>,
    made: RefCell<BTreeMap<String, Option<Arc<Image>>>>,
    /// Whether the app sets the letters of an SVG in the faces it sets its own words in
    /// (`SVG_LETTERS_LEVEL`). One before that has for them what its computer has, or nothing.
    pub sets_letters: bool,
    /// The newest print of each node, by its name in the file.
    pub(super) prints: RefCell<BTreeMap<(String, Part), Print>>,
    /// Each pane of glass lately drawn, by all it is made of. Most are drawn again as what lies
    /// behind them changes.
    lenses: RefCell<Vec<(Vec<u32>, Rc<Lens>)>>,
}

impl Pictures {
    pub fn of(pictures: &document::Pictures, sets_letters: bool) -> Pictures {
        Pictures {
            kept: RefCell::new(pictures.clone()),
            sets_letters,
            ..Pictures::default()
        }
    }

    /// Takes `pictures` in the place of those there were, and says whether it did: not where one
    /// that was asked for is another among them, or the app is known to set letters otherwise. Each
    /// drawing keeps the pictures it was made with, so what shows that one has to be drawn anew, with
    /// others.
    pub fn goes_on(&self, pictures: &document::Pictures, sets_letters: bool) -> bool {
        let is_shown_alike = {
            let (kept, made) = (self.kept.borrow(), self.made.borrow());
            made.keys().all(|name| kept.get(name) == pictures.get(name))
        };
        let goes_on = is_shown_alike && self.sets_letters == sets_letters;
        if goes_on {
            self.kept.replace(pictures.clone());
        }
        goes_on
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

    /// What is shown of the node `name` from now on, where its picture stands in `sight`: nothing of
    /// one that is out of it.
    pub fn print(
        &self,
        name: &str,
        part: Part,
        written: &Rc<Written>,
        sight: Option<Sight>,
    ) -> Option<Print> {
        let mut all = self.prints.borrow_mut();
        let name = (name.to_owned(), part);
        let print = Print::of(written, sight, all.get(&name))?;
        all.insert(name, print.clone());
        Some(print)
    }

    /// The glass a box of `size` is, whose corners are as round as `radii` and which is turned by
    /// `turn`.
    pub fn lens(
        &self,
        glass: &FeLiquidGlass,
        size: [f32; 2],
        radii: [f32; 4],
        turn: &AffineTransform,
    ) -> Option<Rc<Lens>> {
        const KEPT: usize = 32;
        let made_of = [
            glass.light_intensity,
            glass.refraction,
            glass.depth,
            glass.dispersion,
        ];
        let [across, down] = turn.matrix;
        let key = { made_of.iter().chain(&size).chain(&radii) }
            .chain(&across)
            .chain(&down);
        let key: Vec<u32> = key.map(|part| part.to_bits()).collect();
        let mut lenses = self.lenses.borrow_mut();
        if let Some((_, lens)) = lenses.iter().find(|(other, _)| *other == key) {
            return Some(Rc::clone(lens));
        }
        let lens = Rc::new(lens(glass, size, radii, turn)?);
        if lenses.len() == KEPT {
            lenses.remove(0);
        }
        lenses.push((key, Rc::clone(&lens)));
        Some(lens)
    }

    fn make(&self, name: &str) -> Option<Arc<Image>> {
        let kept = self.kept.borrow();
        let bytes = &kept.get(name)?.bytes;
        let format = drawn_format(bytes, Shows { svg: true })?;
        Some(Arc::new(Image::from_bytes(format, bytes.to_vec())))
    }
}
