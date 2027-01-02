//! A node that is a picture, from the SVG it is written as (`svg`) to where it stands on the paper.
use std::cell::Cell;
use std::rc::Rc;

use view::{Image, ImageFormat};

use super::svg::Rest;
use super::*;
use crate::drawing::short;

/// A node, or a few, as a picture.
#[derive(Clone)]
pub struct Print {
    pub image: Arc<Image>,
    /// What it was made of.
    written: Rc<Written>,
    /// What of that it shows.
    shows: Reach,
    /// The scale past which the app would make finer pixels of it than it was last the newest in.
    finest: f32,
    /// How many drawings after the one it was made for it was the newest in.
    stood: usize,
    /// The print of the same node before it, which stays in sight till the app has made this one.
    pub(super) before: Option<Rc<Print>>,
}

/// Not all of it can be told in an SVG, so the app draws it with what it has.
#[derive(Clone, Copy, Debug)]
pub struct Untold;

/// What nodes that are to be a picture are written as, or nothing where none of them is left to see.
type Printed = Result<Option<Rc<Written>>, Untold>;

/// That, for as long as the frame lies on what it lay on then, where any of it shows that. So as
/// something is dragged, each picture that shows more of it is written in the place of the last.
pub struct Kept {
    pub written: Printed,
    lies_on: Option<Vec<u32>>,
}

/// How many drawings a print stays after the one it was last the newest in: an edit under the pointer
/// makes a new one with every picture of the screen, and the app may be that many behind. Each stands
/// in the next, so they add as much to how deep the view's tree is, and each holds its photos.
const BEFORE: usize = 8;

/// Whether a picture of `size` is small beside what is seen. The app makes every picture as fine as
/// it is large on the screen, in sight or not: a small one costs little and is always there, a large
/// one is made of what is near (`Sight`), or a shape zoomed into would cost more with each step and
/// have blurred edges where the app makes no finer one.
pub fn is_small(size: [f32; 2], seen: [f32; 2]) -> bool {
    size.iter().zip(seen).all(|(side, seen)| side * 2. <= seen)
}

/// What is seen of the space a picture stands in, and how large a unit of it is on the screen.
#[derive(Clone, Copy)]
pub struct Sight {
    area: Reach,
    scale: f32,
}

impl Sight {
    /// What of a picture is made, and nothing where that is out of sight. Each other part is another
    /// picture to the app, so what was made of it `before` is kept while it shows all that is seen and
    /// is not too large.
    fn part(self, written: &Written, before: Option<Reach>) -> Option<Reach> {
        let whole = written.reach;
        let [wide, high] = self.area.size();
        if is_small(whole.size(), [wide, high]) {
            return Some(whole);
        }
        let far = wide.max(high);
        // The app makes as many pixels as the next power of two each way, and all of them anew past
        // that. So a square that stays below one by a turn of the wheel costs least.
        let pixels = (far * self.scale * 1.25).log2().ceil().exp2() / 1.13;
        let most = pixels / self.scale;
        let square = |side: f32| {
            let part = whole.and(self.area.square(side.min(most)))?;
            Some(written.roomy(part, most))
        };
        // A pan or a zoom out goes on the way that left the one before behind.
        let ahead = square(far * 1.5)?;
        let needed = whole.and(self.area).unwrap_or(ahead);
        let Some(before) = before.filter(|before| before.and(needed) == Some(needed)) else {
            return Some(ahead);
        };
        match before.size().iter().all(|side| *side < most * 1.01) {
            true => Some(before),
            // So does a zoom in, for which what is made now has to grow.
            false => square(far * 1.12),
        }
    }

    /// The scale to which the app draws a picture over `shows` from the pixels it makes of it here.
    fn finest(self, shows: Reach) -> f32 {
        let [wide, high] = shows.size();
        let side = wide.max(high);
        (side * self.scale).log2().ceil().exp2() / side
    }
}

impl Print {
    /// The print of `written` where that is in `sight` of its space, and `last` was in sight of
    /// the same node: that one still where nothing of it changed, so an edit makes none but the
    /// pictures it changes. There is none of what is out of sight.
    pub fn of(written: &Rc<Written>, sight: Option<Sight>, last: Option<&Print>) -> Option<Print> {
        /// `print`, last the newest so many drawings `ago`, and those before it.
        fn kept(print: &Print, ago: usize) -> Option<Rc<Print>> {
            let before = print.before.as_deref();
            (ago <= BEFORE).then(|| {
                Rc::new(Print {
                    before: before.and_then(|before| kept(before, ago + 1 + print.stood)),
                    ..print.clone()
                })
            })
        }
        let is_alike =
            |last: &&Print| Rc::ptr_eq(&last.written, written) || last.written == *written;
        let alike = last.filter(is_alike);
        let shows = match sight {
            Some(sight) => sight.part(written, alike.map(|last| last.shows))?,
            None => written.reach,
        };
        let finest = sight.map_or(f32::INFINITY, |sight| sight.finest(shows));
        let scale = sight.map_or(1., |sight| sight.scale);
        if let Some(last) = alike.filter(|last| last.shows == shows) {
            let stood = last.stood + 1;
            let before = last.before.as_deref();
            return Some(Print {
                finest,
                stood,
                before: before.and_then(|before| kept(before, 1 + stood)),
                ..last.clone()
            });
        }
        Some(Print {
            image: Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                written.file(shows, scale),
            )),
            written: Rc::clone(written),
            shows,
            finest,
            stood: 0,
            before: last.and_then(|last| kept(last, 1)),
        })
    }

    /// Where it stands, from where its first node begins.
    pub fn area(&self) -> Rectangle {
        self.shows.area()
    }

    /// Where it stands under `next` at `scale`. The app makes the pixels of each picture in the tree
    /// as fine as it is large, also of one that `next` already fades in over. So it grows only as
    /// far as the pixels it has are enough, and is a turn of the wheel behind past that.
    pub(super) fn under(&self, next: &Print, scale: f32) -> Rectangle {
        let (own, next) = (self.area(), next.area());
        let by = (self.finest / scale).min(1.);
        let from = |at: f32, side: f32, own: f32| at + side / 2. + (own - at - side / 2.) * by;
        Rectangle {
            x: from(next.x, next.width, own.x),
            y: from(next.y, next.height, own.y),
            width: own.width * by,
            height: own.height * by,
        }
    }
}

/// A print in the space its first node is placed in, which begins `at` there.
pub struct Stands {
    print: Print,
    at: [f32; 2],
}

impl Stands {
    /// What is not in the picture and stands over it.
    pub fn rest(&self) -> &[Rest] {
        &self.print.written.rest
    }

    pub fn area(&self) -> Rectangle {
        shifted(self.print.area(), self.at)
    }
}

fn shifted(area: Rectangle, [across, down]: [f32; 2]) -> Rectangle {
    Rectangle {
        x: area.x + across,
        y: area.y + down,
        ..area
    }
}

impl Painter<'_> {
    /// The picture `nodes` are where they stand, or none where nothing of them is to be seen: a mask
    /// or a box may hide all it is over, and a large one may be out of sight.
    pub(super) fn print(
        &self,
        nodes: &[(NodeId, AffineTransform)],
        part: Part,
        cuts: &[Cut],
    ) -> Result<Option<Stands>, Untold> {
        // A picture begins where its first node does, so a node that only moved is the same picture.
        let Some([left, top]) = nodes.first().map(|(_, at)| [at.x(), at.y()]) else {
            return Ok(None);
        };
        let moved = |(id, at): &(NodeId, AffineTransform)| {
            // From afar a node is placed by all that is round it, which may move it by less than is
            // written down and turn a nought's sign. It is the same picture for that.
            let [[a, c, x], [b, d, y]] = at.matrix;
            let matrix = [
                [a + 0., c + 0., short(x - left)],
                [b + 0., d + 0., short(y - top)],
            ];
            (*id, AffineTransform { matrix })
        };
        let cut = |cut: &Cut| Cut {
            area: Rectangle {
                x: short(cut.area.x - left),
                y: short(cut.area.y - top),
                ..cut.area
            },
            radii: cut.radii,
        };
        let nodes: Vec<_> = nodes.iter().map(moved).collect();
        let cuts: Vec<Cut> = cuts.iter().map(cut).collect();
        let at = [left, top];
        let Some(written) = self.written(&nodes, part, &cuts)? else {
            return Ok(None);
        };
        let Laid { pictures, .. } = self.drawing;
        let print = nodes.first().and_then(|(id, placed)| {
            pictures.print(
                self.drawing.ids.get(id)?,
                part,
                &written,
                self.sight(*id, placed),
            )
        });
        Ok(print.map(|print| Stands { print, at }))
    }

    /// What is seen, in the space the node `id` is `placed` in.
    fn sight(&self, id: NodeId, placed: &AffineTransform) -> Option<Sight> {
        let world = self.drawing.geometry.get_world_transform(&id)?;
        let there = placed.compose(&world.inverse()?);
        Some(Sight {
            area: Reach::from(self.seen?.area?).placed(&there),
            scale: self.scale,
        })
    }

    fn written(&self, nodes: &[(NodeId, AffineTransform)], part: Part, cuts: &[Cut]) -> Printed {
        let named = |id: NodeId| [id as u32, (id >> 32) as u32];
        let mut key = vec![part as u32, self.faint.to_bits()];
        key.extend(named(self.hides.unwrap_or(NodeId::MAX)));
        for (id, placed) in nodes {
            key.extend(named(*id));
            key.extend(
                placed
                    .matrix
                    .as_flattened()
                    .iter()
                    .map(|part| part.to_bits()),
            );
        }
        for cut in cuts {
            let area = [cut.area.x, cut.area.y, cut.area.width, cut.area.height];
            key.extend(area.iter().chain(&cut.radii).map(|part| part.to_bits()));
        }
        let is_still = |kept: &&Kept| {
            let on = kept.lies_on.as_ref();
            on.is_none_or(|on| *on == self.beneath.key())
        };
        if let Some(kept) = self.drawing.prints.borrow().get(&key).filter(is_still) {
            return kept.written.clone();
        }
        let (graph, pictures) = (&self.drawing.scene.graph, &self.drawing.pictures);
        let is_mostly_told = match (nodes, part) {
            ([(id, placed)], Part::Whole) => { graph.get_node(id) }
                .is_ok_and(|node| is_told_but_for_a_few(node, pictures, placed)),
            _ => false,
        };
        let can_be_written =
            { nodes.iter() }.all(|(id, _)| can_be_written(graph, pictures, *id, part));
        let (written, lies_on) = match can_be_written || is_mostly_told {
            true => {
                let (written, lies_on) = svg::written(self, nodes, part, cuts);
                (Ok(written.map(Rc::new)), lies_on)
            }
            false => (Err(Untold), false),
        };
        let kept = Kept {
            written: written.clone(),
            lies_on: lies_on.then(|| self.beneath.key()),
        };
        self.drawing.prints.borrow_mut().insert(key, kept);
        written
    }

    /// A print where it stands, in a space that begins at `from`.
    pub(super) fn shown(&self, stands: Stands, from: [f32; 2]) -> Div {
        let Stands { print, at } = stands;
        let picture = self.over(&print, print.area(), [from[0] - at[0], from[1] - at[1]]);
        div().absolute().left(px(0.)).top(px(0.)).child(picture)
    }

    /// A print over `area`, in a space that begins at `from`, and under it, until the app has made
    /// it, the one before.
    fn over(&self, print: &Print, area: Rectangle, from: [f32; 2]) -> Img {
        let place = shifted(area, from.map(|from| -from));
        let picture = self.picture(Arc::clone(&print.image), place, [0.; 4]);
        let Some(before) = print.before.as_deref() else {
            return picture;
        };
        let under = before.under(print, self.scale);
        let before = Cell::new(Some(self.over(before, under, [area.x, area.y])));
        picture.with_loading(move || match before.take() {
            Some(before) => before.into_any_element(),
            None => div().into_any_element(),
        })
    }

    /// The runs of `children` that are one picture with the mask at the end of each.
    pub(super) fn masked(&self, children: &[NodeId]) -> Vec<(usize, usize)> {
        let mut runs = masked(&self.drawing.scene.graph, children);
        runs.retain(|(_, at)| self.drawing.pictured.get(&children[*at]) == Some(&Part::Masked));
        runs
    }
}
