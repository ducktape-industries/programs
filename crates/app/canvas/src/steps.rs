//! The steps of a draw, done one after another in Grida's editor, and what they ask for from other
//! files: a picture, and a node of another canvas.
use std::collections::BTreeMap;

use canvas_document::layout::Layout;
use canvas_document::letters;
use grida::node::schema::{Node, TextSpanNodeRec};
use grida_editor::document::{Fragment, PropPatch};
use model_wire::picture;
use program::{Error, invalid};

use crate::board::{Board, Piece, Side, Way};
use crate::edges::{Edges, HAIR};
use crate::parts::{self, Face, Ground, SIDES};
use crate::seen::Seen;
use crate::{Align, ButtonKind, Drawing, Look, Place, Set, Step, What, lines, work};

/// How far below the others a new screen stands.
const SCREENS_APART: f32 = 60.;

/// What reads a whole file by its path.
pub type Reads<'r> = &'r dyn Fn(&str) -> Result<Vec<u8>, Error>;

/// The files the steps ask for, a canvas read but once.
struct Shelf<'r> {
    reads: Reads<'r>,
    canvases: BTreeMap<String, Seen>,
}

impl Shelf<'_> {
    fn canvas(&mut self, path: &str) -> Result<&Seen, Error> {
        if !self.canvases.contains_key(path) {
            let read = work::read(path, &(self.reads)(path)?)?;
            self.canvases.insert(path.to_owned(), Seen::of(read));
        }
        self.canvases
            .get(path)
            .ok_or_else(|| invalid(format!("{path} was not read")))
    }
}

/// The steps for one screen, or for the whole canvas where `screen` is none.
struct Steps<'b, 'r> {
    board: &'b mut Board,
    shelf: &'b mut Shelf<'r>,
    screen: Vec<String>,
    /// What the steps named, by the ids the document has them under.
    touched: Vec<String>,
}

/// Does what is asked for, and answers what it was done to.
pub fn draw(board: &mut Board, drawing: &Drawing, reads: Reads<'_>) -> Result<Vec<String>, Error> {
    if drawing.steps.is_empty() {
        return Err(invalid("steps is empty: say what to draw"));
    }
    let screens = drawing.frames.as_deref().unwrap_or_default().iter();
    let screens = screens.map(|frame| Ok(vec![board.seen.find(frame, &[])?]));
    let screens = screens.collect::<Result<Vec<_>, Error>>()?;
    let screens = match screens.is_empty() {
        true => vec![Vec::new()],
        false => screens,
    };
    let mut touched = Vec::new();
    let mut shelf = Shelf {
        reads,
        canvases: BTreeMap::new(),
    };
    for screen in screens {
        let mut steps = Steps {
            board: &mut *board,
            shelf: &mut shelf,
            screen,
            touched: Vec::new(),
        };
        for (step, at) in drawing.steps.iter().zip(1..) {
            steps.does(step).map_err(|error| {
                let place = steps.screen.first().map(|id| format!(" in {id}"));
                let place = place.unwrap_or_default();
                Error::new(
                    error.code,
                    format!("step {at}{place}, nothing was drawn: {}", error.message),
                )
            })?;
        }
        touched.extend(steps.touched);
    }
    Ok(touched)
}

impl Steps<'_, '_> {
    fn does(&mut self, step: &Step) -> Result<(), Error> {
        match step {
            Step::Frame {
                name,
                width,
                height,
                dark,
            } => self.frame(name, [*width, *height].map(|side| side as f32), *dark),
            Step::Add { name, what, at } => self.add(name, what, at),
            Step::Change { node, set } => self.change(node, set),
            Step::Move { node, to } => self.moves(node, to),
            Step::Remove { node, close } => {
                let id = self.find(node)?;
                match close {
                    Some(true) => self.board.closes(&id),
                    Some(false) | None => self.board.removes(&id),
                }
            }
        }
    }

    fn find(&self, said: &str) -> Result<String, Error> {
        self.board.seen.find(said, &self.screen)
    }

    fn is_new(&self, name: &str) -> Result<(), Error> {
        if name.trim().is_empty() {
            return Err(invalid("name is empty: give it one to call it by later"));
        }
        let seen = &self.board.seen;
        let own = seen.named(name, &self.screen);
        let taken = own.first().cloned();
        match taken.or_else(|| seen.has(name).then(|| name.to_owned())) {
            Some(id) => Err(invalid(format!(
                "\"{name}\" is there already ({id}): change that one, or give this one a name of its own"
            ))),
            None => Ok(()),
        }
    }

    /// What the look of a thing within `holds` follows from.
    fn ground(&self, holds: Option<&str>) -> Ground {
        let seen = &self.board.seen;
        let is_dark = seen.is_dark(holds, &self.board.scene);
        let screen = (self.screen.first().cloned()).or_else(|| Some(seen.root(holds?)));
        let screen = screen.and_then(|id| seen.edges(&id));
        Ground::on(is_dark, screen.map_or(f32::INFINITY, |edges| edges.wide()))
    }

    fn frame(&mut self, name: &str, size: [f32; 2], dark: Option<bool>) -> Result<(), Error> {
        if !self.screen.is_empty() {
            return Err(invalid(
                "a new screen stands in no other: leave frames out, and name the new one in the places of the steps after it",
            ));
        }
        self.is_new(name)?;
        let is_dark = dark.unwrap_or_else(|| {
            let seen = &self.board.seen;
            let last = seen.children(&self.board.scene).last();
            self.ground(last.map(String::as_str)).is_dark
        });
        let id = self.board.new_id();
        let screen = Ground::on(is_dark, size[0]).screen(id, name, size)?;
        let id = self.board.adds_a_screen(screen, SCREENS_APART)?;
        self.touched.push(id);
        Ok(())
    }

    fn add(&mut self, name: &str, what: &What, at: &Place) -> Result<(), Error> {
        self.is_new(name)?;
        let anchor = self.find(at.node())?;
        let holds = match at {
            Place::Within { .. } => Some(anchor.clone()),
            _ => self.board.seen.parent(&anchor).cloned(),
        };
        let ground = self.ground(holds.as_deref());
        let long = self.filled(&anchor, at);
        let ids = [(); 4].map(|()| self.board.new_id());
        let [id, inner, ..] = ids.clone();
        let wide = |width: Option<u32>| match (width, long, at) {
            (Some(width), ..) => Some(width as f32),
            (None, Some(long), Place::Under(_) | Place::Over(_)) => Some(long),
            _ => None,
        };
        let fragment = match what {
            What::Button {
                words,
                kind,
                width,
                icon,
            } => {
                let face = Face {
                    words,
                    icon: icon.as_deref(),
                    kind: kind.unwrap_or_default(),
                    wide: wide(*width),
                };
                ground.button(ids, name, face)?
            }
            What::Icon { lucide, size, look } => {
                let size = size.map(|size| size as f32);
                ground.icon([id, inner], name, lucide, size, look.as_ref())?
            }
            What::Shape { path, look } => ground.shape(id, name, path, look.as_ref())?,
            What::Picture {
                file,
                width,
                height,
                look,
            } => {
                let bytes = (self.shelf.reads)(file)?;
                let (ext, [own, tall]) = pictured(file, &bytes)?;
                let wide = wide(*width).unwrap_or(own);
                let high = height.map_or((wide * tall / own).round(), |high| high as f32);
                let source = self.board.picture(ext, &bytes);
                ground.picture(id, name, source, [wide, high], look.as_ref())?
            }
            What::Text { words, width, look } => {
                ground.text(id, name, words, wide(*width), look.as_ref())?
            }
            What::Box {
                width,
                height,
                look,
            } => {
                let own = [*width, *height].map(|side| side as f32);
                let size = match (long, at) {
                    (Some(long), Place::Under(_) | Place::Over(_)) => [long, own[1]],
                    (Some(long), Place::RightOf(_) | Place::LeftOf(_)) => [own[0], long],
                    _ => own,
                };
                ground.boxed(id, name, size, look.as_ref())?
            }
            What::Copy {
                of,
                from,
                words,
                dark,
            } => {
                let other = from.as_ref().map(|from| self.shelf.canvas(from));
                let other = other.transpose()?;
                let of = match (other, from) {
                    (Some(other), Some(from)) => other.find(of, &[]).map_err(|error| {
                        Error::new(error.code, format!("{from}: {}", error.message))
                    })?,
                    _ => {
                        let seen = &self.board.seen;
                        seen.find(of, &self.screen)
                            .or_else(|_| seen.find(of, &[]))?
                    }
                };
                let was_dark = other.unwrap_or(&self.board.seen).is_on_dark(&of);
                let mut fragment = self.board.another(other, &of, name)?;
                let is_dark = dark.unwrap_or(match holds {
                    Some(_) => ground.is_dark,
                    None => was_dark,
                });
                let ground = Ground { is_dark, ..ground };
                ground.turns(&mut fragment, was_dark);
                if let Some(words) = words {
                    says(&mut fragment, words)?;
                }
                fragment
            }
        };
        let laid = Layout::of_fragment(&fragment);
        let size = laid.and_then(|laid| laid.bounds(&fragment.id));
        let size = size.map_or([0., 0.], |size| [size.width, size.height]);
        let id = self.place(Piece::New(Box::new(fragment)), size, &anchor, at)?;
        self.touched.push(id);
        Ok(())
    }

    /// How long a place that is to be filled is.
    fn filled(&self, anchor: &str, at: &Place) -> Option<f32> {
        let beside = at.beside()?;
        let edges = self.board.seen.edges(anchor)?;
        let is_filled = beside.align == Some(Align::Fill);
        is_filled.then(|| match at {
            Place::Under(_) | Place::Over(_) => edges.wide(),
            Place::RightOf(_) | Place::LeftOf(_) | Place::Within { .. } => edges.high(),
        })
    }

    fn place(
        &mut self,
        piece: Piece,
        size: [f32; 2],
        anchor: &str,
        at: &Place,
    ) -> Result<String, Error> {
        let (way, is_before) = match at {
            Place::Within { x, y, .. } => {
                return self.board.within(piece, anchor, [*x as f32, *y as f32]);
            }
            Place::Under(_) => (Way::Down, false),
            Place::Over(_) => (Way::Down, true),
            Place::RightOf(_) => (Way::Right, false),
            Place::LeftOf(_) => (Way::Right, true),
        };
        let beside = at.beside();
        let side = Side {
            of: anchor,
            way,
            is_before,
            gap: beside.map_or(0, |beside| beside.gap) as f32,
            along: beside.and_then(|beside| beside.align).unwrap_or_default(),
        };
        self.board.beside(piece, size, side)
    }

    fn moves(&mut self, node: &str, to: &Place) -> Result<(), Error> {
        let id = self.find(node)?;
        let anchor = self.find(to.node())?;
        if self.board.seen.is_in(&anchor, &id) {
            return Err(invalid(format!("{id} can't stand beside or within itself")));
        }
        if let Some(long) = self.filled(&anchor, to) {
            let is_across = matches!(to, Place::Under(_) | Place::Over(_));
            let (width, height) = match is_across {
                true => (Some(long as u32), None),
                false => (None, Some(long as u32)),
            };
            self.sets(
                &id,
                &Set {
                    width,
                    height,
                    ..Set::default()
                },
            )?;
        }
        let edges = self.board.seen.edges(&id);
        let size = edges.map_or([0., 0.], |edges| [edges.wide(), edges.high()]);
        self.place(Piece::Own(id.clone()), size, &anchor, to)?;
        self.touched.push(id);
        Ok(())
    }

    fn change(&mut self, node: &str, set: &Set) -> Result<(), Error> {
        let id = self.find(node)?;
        if *set == Set::default() {
            return Err(invalid("set is empty: say what of the node changes"));
        }
        self.sets(&id, set)?;
        self.touched.push(id);
        Ok(())
    }

    fn sets(&mut self, id: &str, set: &Set) -> Result<(), Error> {
        let parent = self.board.seen.parent(id).cloned();
        let above = self.board.above(parent.as_deref());
        let was = self.board.seen.edges(id);
        let ground = self.ground(Some(parent.as_deref().unwrap_or(id)));
        let is_a_text = self.board.seen.words(id).is_some();
        match (is_a_text, self.board.seen.icon(id)) {
            (true, _) => self.sets_a_text(id, set, ground)?,
            (false, Some(icon)) => self.sets_an_icon(id, &icon, set, ground)?,
            (false, None) => self.sets_a_box(id, set, ground)?,
        }
        let own = PropPatch {
            name: set.name.clone(),
            active: set.hidden.map(|hidden| !hidden),
            ..PropPatch::default()
        };
        let changes_the_node = own.name.is_some() || own.active.is_some();
        if changes_the_node {
            self.board.patch(id, own)?;
        }
        if let (Some(was), Some(is)) = (was, self.board.seen.edges(id)) {
            self.board.settles(id, was, is, Way::Right)?;
            self.board.settles(id, was, is, Way::Down)?;
        }
        self.board.spreads(above)
    }

    fn sets_a_text(&mut self, id: &str, set: &Set, ground: Ground) -> Result<(), Error> {
        let is_for_a_box = set.height.is_some() || set.kind.is_some() || set.icon.is_some();
        if is_for_a_box {
            return Err(invalid(format!(
                "{id} is a text: it is as high as its lines are, and a kind and an icon are a button's"
            )));
        }
        let is_of_the_letters = set.words.is_some() || set.width.is_some() || set.look.is_some();
        if !is_of_the_letters {
            return Ok(());
        }
        self.board.text(id)?;
        self.board.rewrite(id, |node| {
            let Node::TextSpan(text) = node else {
                return Ok(());
            };
            if let Some(words) = &set.words {
                words.clone_into(&mut text.text);
            }
            if let Some(width) = set.width {
                text.width = Some(width as f32);
            }
            match &set.look {
                Some(look) => ground.sets(text, look),
                None => Ok(()),
            }
        })
    }

    /// Draws an icon anew: another one, or this one in another size or colour.
    fn sets_an_icon(
        &mut self,
        id: &str,
        icon: &str,
        set: &Set,
        ground: Ground,
    ) -> Result<(), Error> {
        let is_for_others = set.words.is_some() || set.kind.is_some();
        if is_for_others {
            return Err(invalid(format!(
                "{id} is an icon: it has no words and no kind, only an icon, a width and a look"
            )));
        }
        let seen = &self.board.seen;
        let (Some([traced]), Some(edges)) = (seen.children(id).first_chunk(), seen.edges(id))
        else {
            return Ok(());
        };
        let traced = traced.clone();
        let Some(Node::Vector(was)) = seen.node(&traced) else {
            return Ok(());
        };
        let size = set.width.or(set.height).map(|side| side as f32);
        let look = set.look.clone().unwrap_or_default();
        let square = ground.of_an_icon(&look)?;
        let name = set.icon.as_deref().unwrap_or(icon);
        let mut is = lines::icon(name, size.unwrap_or_else(|| edges.wide()))?;
        is.layout_child = was.layout_child.clone();
        is.strokes = match &look.fill {
            Some(fill) => ground.paints(fill)?,
            None => was.strokes.clone(),
        };
        self.board.rewrite(&traced, |node| {
            *node = Node::Vector(is);
            Ok(())
        })?;
        if name != icon {
            let named = PropPatch {
                name: Some(name.to_owned()),
                ..PropPatch::default()
            };
            self.board.patch(&traced, named)?;
        }
        let square = PropPatch {
            size: size.map(|size| (Some(size), Some(size))),
            ..square
        };
        self.board.patch(id, square)
    }

    /// Has the one icon in a box be another.
    fn sets_the_icon_in(&mut self, id: &str, icon: &str, ground: Ground) -> Result<(), Error> {
        let seen = &self.board.seen;
        let icons = seen.whole(id).into_iter();
        let mut icons = icons.filter_map(|id| Some((seen.icon(&id)?, id)));
        let (Some((was, one)), None) = (icons.next(), icons.next()) else {
            return Err(invalid(format!(
                "{id} doesn't have one icon in it: change the icon itself, or add one"
            )));
        };
        let set = Set {
            icon: Some(icon.to_owned()),
            ..Set::default()
        };
        self.sets_an_icon(&one, &was, &set, ground)
    }

    fn sets_a_box(&mut self, id: &str, set: &Set, ground: Ground) -> Result<(), Error> {
        let seen = &self.board.seen;
        let (Some(node), Some(edges)) = (seen.node(id), seen.edges(id)) else {
            return Err(invalid(format!("Grida's editor doesn't have {id}")));
        };
        let size = [edges.wide(), edges.high()];
        let has_a_border = parts::has_a_border(node) || set.kind.is_some();
        let inside = seen.whole(id).into_iter();
        let texts: Vec<String> = inside.filter(|id| seen.words(id).is_some()).collect();
        let look = set.look.clone().unwrap_or_default();
        let [own, letters] = parts::parted(&look);
        parts::takes(node, if texts.is_empty() { &look } else { &own })?;
        if let Some(icon) = &set.icon {
            self.sets_the_icon_in(id, icon, ground)?;
        }
        let mut patch = match set.kind {
            Some(kind) => self.dresses(id, kind, ground)?,
            None => PropPatch::default(),
        };
        let dyes = ground.dyes(&own, has_a_border)?;
        patch = PropPatch {
            fills: dyes.fills.or(patch.fills),
            strokes: dyes.strokes.or(patch.strokes),
            stroke_width: dyes.stroke_width.or(patch.stroke_width),
            ..dyes
        };
        let label = self.label(id);
        let mut wide = set.width.map(|width| width as f32);
        let changes_the_words = set.words.is_some() || letters != Look::default();
        if changes_the_words {
            let [text] = texts.as_slice() else {
                return Err(invalid(format!(
                    "{id} has {} texts in it, so its words are nobody's to guess: change the text itself",
                    texts.len()
                )));
            };
            let was = self.board.text(text)?;
            let mut is = was.clone();
            if let Some(words) = &set.words {
                words.clone_into(&mut is.text);
            }
            ground.shapes(&mut is, &letters)?;
            wide = wide.or_else(|| self.needs(id, text, label.as_ref(), [&was, &is]));
            self.board.rewrite(text, |node| {
                *node = Node::TextSpan(is);
                Ok(())
            })?;
        }
        if let Some(wide) = wide {
            // Words that have the whole width of what they stand in have it still.
            for text in &texts {
                let own = self.board.text(text).ok().and_then(|text| text.width);
                let is_as_wide = own.is_some_and(|own| (own - size[0]).abs() <= HAIR);
                if is_as_wide {
                    self.board.rewrite(text, |node| {
                        if let Node::TextSpan(text) = node {
                            text.width = Some(wide);
                        }
                        Ok(())
                    })?;
                }
            }
        }
        let high = set.height.map(|height| height as f32);
        let is_sized = wide.is_some() || high.is_some();
        patch.size = is_sized.then_some((wide, high));
        self.board.patch(id, patch)?;
        label.map_or(Ok(()), |label| self.stands_again(id, &label, size))
    }

    /// Gives what stands in a box the colour a kind of button has it in, and answers the box's own.
    fn dresses(&mut self, id: &str, kind: ButtonKind, ground: Ground) -> Result<PropPatch, Error> {
        let (dress, letters) = ground.dress(kind)?;
        for part in self.board.seen.whole(id) {
            let seen = &self.board.seen;
            let is_a_text = seen.words(&part).is_some();
            let is_an_icons = seen
                .parent(&part)
                .is_some_and(|parent| seen.icon(parent).is_some());
            let mut set = PropPatch::default();
            match (is_a_text, is_an_icons) {
                (true, _) => set.fills = Some(letters.clone()),
                (false, true) => set.strokes = Some(letters.clone()),
                (false, false) => continue,
            }
            self.board.patch(&part, set)?;
        }
        Ok(dress)
    }

    /// What stands in a box as on a button, where nothing else does: an arrow at the far end of a row
    /// goes its own way.
    fn label(&self, id: &str) -> Option<Label> {
        let seen = &self.board.seen;
        let of = seen.edges(id)?;
        let shown = seen
            .children(id)
            .iter()
            .filter(|child| seen.is_shown(child));
        let mut texts = 0;
        let mut parts = Vec::new();
        for child in shown {
            let is_a_text = seen.words(child).is_some();
            let is_part = is_a_text || seen.icon(child).is_some();
            if !is_part || self.board.is_placed_by_its_flow(child) {
                return None;
            }
            texts += usize::from(is_a_text);
            parts.push((child.clone(), seen.edges(child)?.from([of.left, of.top])));
        }
        parts.sort_by(|(_, one), (_, other)| one.left.total_cmp(&other.left));
        let is_label = match parts.as_slice() {
            [_] => true,
            [(_, first), (_, second)] => {
                let apart = second.left - first.right;
                texts == 1 && (-HAIR..=SIDES + HAIR).contains(&apart)
            }
            _ => false,
        };
        is_label.then_some(Label { parts })
    }

    /// How wide a box has to be for its text `was` to be what it `is`, where that is another width
    /// than it has. One that was as wide as its words is so again, and a wider one keeps its width
    /// until they need more.
    fn needs(
        &self,
        id: &str,
        text: &str,
        label: Option<&Label>,
        [was, is]: [&TextSpanNodeRec; 2],
    ) -> Option<f32> {
        let seen = &self.board.seen;
        let of = seen.edges(id)?;
        let spans = (was.width).is_some_and(|own| (own - of.wide()).abs() <= HAIR);
        let is_its_own = seen.parent(text).is_some_and(|parent| parent == id);
        let says_how_wide = is_its_own && (spans || was.width.is_none());
        if !says_how_wide || seen.words(text)?.lines != 1 {
            return None;
        }
        let ends = label.and_then(Label::ends);
        let [first, last] = ends.map_or([text, text], |ends| ends.map(|(id, _)| id.as_str()));
        let first = seen.ink(first)?.from([of.left, of.top]);
        let last = seen.ink(last)?.from([of.left, of.top]);
        let free = [first.left, of.wide() - last.right];
        let is_as_wide = label.is_some() && free.iter().all(|free| *free <= SIDES + 1.);
        let is_in_the_middle = label.map_or(spans, |label| label.is_in_the_middle(of.wide()));
        let before = match is_in_the_middle {
            true => free[0].clamp(0., SIDES),
            false => free[0],
        };
        let line = last.right - first.left + long(is) - long(was);
        let least = (before + line + free[1].clamp(0., SIDES)).ceil();
        let is_another = match is_as_wide {
            true => (least - of.wide()).abs() > HAIR,
            false => least > of.wide() + HAIR,
        };
        is_another.then_some(least)
    }

    /// Has a label stand in its box, which was `was` large, as it stood there: in the middle where it
    /// was in the middle, else where it began.
    fn stands_again(&mut self, id: &str, label: &Label, was: [f32; 2]) -> Result<(), Error> {
        let sides = |edges: Edges| [edges.wide(), edges.high()];
        let seen = &self.board.seen;
        let now = seen.edges(id).map_or(was, sides);
        let stood = label.parts.iter();
        let are = stood
            .clone()
            .map(|(id, stood)| sides(seen.edges(id).unwrap_or(*stood)));
        let are: Vec<[f32; 2]> = are.collect();
        let were: Vec<[f32; 2]> = stood.map(|(_, stood)| sides(*stood)).collect();
        let before = parts::in_the_middle(was, &were, label.apart());
        let after = parts::in_the_middle(now, &are, label.apart());
        let shifts = before.iter().zip(&after);
        let shifts = shifts.map(|(before, after)| [after[0] - before[0], after[1] - before[1]]);
        let shifts: Vec<[f32; 2]> = shifts.collect();
        let begins = match (label.is_in_the_middle(was[0]), shifts.first()) {
            (false, Some([across, _])) => *across,
            _ => 0.,
        };
        for ((id, stood), [across, down]) in label.parts.iter().zip(shifts) {
            let x = stood.left + across - begins;
            let y = match is_middle(stood.top, stood.bottom, was[1]) {
                true => stood.top + down,
                false => stood.top,
            };
            let set = PropPatch {
                position: Some((x, y)),
                ..PropPatch::default()
            };
            let has_moved = (x, y) != (stood.left, stood.top);
            if has_moved {
                self.board.patch(id, set)?;
            }
        }
        Ok(())
    }
}

/// What stands in a box as on a button: a text, an icon or one beside the other, from the left, and
/// where each stands from the box's corner.
struct Label {
    parts: Vec<(String, Edges)>,
}

impl Label {
    fn ends(&self) -> Option<[&(String, Edges); 2]> {
        Some([self.parts.first()?, self.parts.last()?])
    }

    fn apart(&self) -> f32 {
        match self.parts.as_slice() {
            [(_, first), (_, second)] => second.left - first.right,
            _ => 0.,
        }
    }

    fn is_in_the_middle(&self, wide: f32) -> bool {
        self.ends()
            .is_some_and(|[(_, first), (_, last)]| is_middle(first.left, last.right, wide))
    }
}

/// Whether what goes from `start` to `end` is in the middle of `long`, as far as eyes can tell.
fn is_middle(start: f32, end: f32, long: f32) -> bool {
    ((start + end - long) / 2.).abs() <= 2.
}

/// What a picture's own bytes say it is, and how large.
fn pictured(file: &str, bytes: &[u8]) -> Result<(&'static str, [f32; 2]), Error> {
    let format = picture::format(bytes);
    let sides = format.and_then(|format| Some((format, picture::dimensions(bytes, format)?)));
    match sides {
        Some((format, (wide @ 1.., high @ 1..))) => {
            Ok((format.extension(), [wide, high].map(|side| side as f32)))
        }
        _ => Err(invalid(format!(
            "{file} is no picture a canvas shows: it shows a png, a jpeg, a gif or a webp"
        ))),
    }
}

/// How long a text's words are on one line.
fn long(text: &TextSpanNodeRec) -> f32 {
    let lines = letters::lines(&text.text, &text.text_style, None, None);
    lines.size.max_width
}

/// Has the texts of a copy say other words, in their order.
fn says(copy: &mut Fragment, words: &[String]) -> Result<(), Error> {
    fn say<'w>(fragment: &mut Fragment, words: &mut impl Iterator<Item = &'w String>) {
        if let Node::TextSpan(text) = &mut fragment.node
            && let Some(said) = words.next()
        {
            said.clone_into(&mut text.text);
            fragment.name = Some(said.clone());
        }
        fragment
            .children
            .iter_mut()
            .for_each(|child| say(child, words));
    }
    let mut left = words.iter();
    say(copy, &mut left);
    match left.len() {
        0 => Ok(()),
        left => Err(invalid(format!(
            "words has {left} more than there are texts in what is copied"
        ))),
    }
}
