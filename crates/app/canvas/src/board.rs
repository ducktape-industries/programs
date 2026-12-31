//! A canvas opened in Grida's editor to be drawn on: what is done in it is told of the document at
//! once, and what stands is read from that, so nothing is said of a node that its file does not say.
use canvas_document::changes::Changes;
use grida::cg::types::ResourceRef;
use grida::node::schema::{Node, TextSpanNodeRec};
use grida_editor::document::{Fragment, Id, Mutation, PropPatch};
use grida_editor::editor::{Editor, Recording};
use grida_editor::history::Origin;
use program::{Error, invalid};

use crate::Align;
use crate::edges::{Edges, HAIR, Moved, Put, close, grown, is_snug, make_room, next_under};
use crate::parts::set_down;
use crate::seen::Seen;

pub struct Board {
    editor: Editor,
    changes: Changes,
    pub seen: Seen,
    pub scene: String,
    made: usize,
}

/// Which way things make room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Down,
    Right,
}

/// A place beside another node: which way from it, how far, and how what is put there lies along it.
pub struct Side<'a> {
    pub of: &'a str,
    pub way: Way,
    pub is_before: bool,
    pub gap: f32,
    pub along: Align,
}

/// What a node is put down as: something new, or one of the canvas's own put elsewhere.
pub enum Piece {
    New(Box<Fragment>),
    Own(String),
}

/// Where what is `across` long begins along `beside`.
fn start(along: Align, beside: Edges, across: f32) -> f32 {
    match along {
        Align::Start | Align::Fill => beside.left,
        Align::Center => beside.left + (beside.wide() - across) / 2.,
        Align::End => beside.right - across,
    }
}

impl Way {
    fn faces(self, edges: Edges) -> Edges {
        match self {
            Way::Down => edges,
            Way::Right => edges.turned(),
        }
    }
}

fn refused(error: impl std::fmt::Display) -> Error {
    invalid(format!("Grida's editor refuses it: {error}"))
}

impl Board {
    /// One scene of a canvas, `stem` beginning the ids of what is made on it.
    pub fn open(seen: Seen, scene: &str, stem: &str) -> Result<Board, Error> {
        let Some((editor, mut changes)) = Changes::open_shut(&seen.document, scene) else {
            return Err(invalid("Grida's editor doesn't read this canvas"));
        };
        changes.stem(stem.to_owned());
        Ok(Board {
            editor,
            changes,
            seen,
            scene: scene.to_owned(),
            made: 0,
        })
    }

    /// The node someone means, with the frame it stands in opened: what is done to it is done in the
    /// editor, which has a frame's nodes from then on.
    pub fn find(&mut self, said: &str, within: &[String]) -> Result<String, Error> {
        let id = self.seen.find(said, within)?;
        self.opens(&id)?;
        Ok(id)
    }

    fn opens(&mut self, id: &str) -> Result<(), Error> {
        let frame = self.seen.root(id);
        match self.changes.opens(&frame, &mut self.editor) {
            true => Ok(()),
            false => Err(invalid(format!("Grida's editor doesn't read {frame}"))),
        }
    }

    pub fn new_id(&mut self) -> Id {
        self.made += 1;
        format!("n{}", self.made)
    }

    pub fn does(&mut self, batch: Vec<Mutation>) -> Result<(), Error> {
        if batch.is_empty() {
            return Ok(());
        }
        (self.editor)
            .dispatch(batch, Origin::Agent, Recording::Silent)
            .map_err(refused)?;
        // What a view would paint anew. The editor looks through all of it at each node a step touches.
        self.editor.take_damage();
        if let Some(did) = self.changes.takes(&self.editor) {
            self.seen.does(&did);
        }
        Ok(())
    }

    fn patched(&self, id: &str, set: PropPatch) -> Mutation {
        Mutation::Patch {
            id: self.changes.id(id),
            set: Box::new(set),
        }
    }

    pub fn patch(&mut self, id: &str, set: PropPatch) -> Result<(), Error> {
        let patch = self.patched(id, set);
        self.does(vec![patch])
    }

    /// Whether what holds a node places it, in a row or a column of its own.
    pub fn is_placed_by_its_flow(&self, id: &str) -> bool {
        self.editor.document().is_layout_owned(&self.changes.id(id))
    }

    /// Changes the record of a node nothing stands in, where it stands.
    pub fn rewrite(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut Node) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let own = self.changes.id(id);
        let copy = self.editor.document();
        let parent = copy.node_parent(&own).flatten();
        let index = copy
            .children(parent.as_ref())
            .iter()
            .position(|one| *one == own);
        let (Some(mut fragment), Some(index)) = (copy.capture(&own), index) else {
            return Err(invalid(format!("Grida's editor doesn't have {id}")));
        };
        change(&mut fragment.node)?;
        self.does(vec![
            Mutation::Remove { id: own },
            Mutation::Insert {
                parent,
                index,
                fragment: Box::new(fragment),
            },
        ])
    }

    pub fn text(&self, id: &str) -> Result<TextSpanNodeRec, Error> {
        match self.seen.node(id) {
            Some(Node::TextSpan(text)) => Ok(text.clone()),
            Some(Node::AttributedText(_)) => Err(invalid(format!(
                "{id} is set in more than one style, which no draw changes: remove it and add a text in its place"
            ))),
            _ => Err(invalid(format!("{id} is no text"))),
        }
    }

    pub fn removes(&mut self, id: &str) -> Result<(), Error> {
        let id = self.changes.id(id);
        self.does(vec![Mutation::Remove { id }])
    }

    /// Another of a node, of this canvas or of `other`, with all that stands in it, not put down yet.
    pub fn another(
        &mut self,
        other: Option<&Seen>,
        id: &str,
        name: &str,
    ) -> Result<Fragment, Error> {
        let of = &other.unwrap_or(&self.seen).document;
        let copy = self.changes.pasted(of, id);
        let mut copy = copy.ok_or_else(|| invalid(format!("Grida's editor doesn't read {id}")))?;
        copy.name = Some(name.to_owned());
        Ok(copy)
    }

    /// Has the canvas hold a picture, and says what a box filled with it names it by.
    pub fn picture(&mut self, ext: &str, bytes: &[u8]) -> ResourceRef {
        self.changes.keeps_picture(ext, bytes)
    }

    /// The document's name for what was put down.
    pub fn name_of(&self, id: &Id) -> String {
        self.changes.name(id)
    }

    /// Puts a piece down within `parent`, before the child at `index`, at `at` on the canvas or where
    /// the flow it stands in has it, along with what else that moves.
    fn puts(
        &mut self,
        piece: Piece,
        parent: Option<&String>,
        index: usize,
        at: Option<[f32; 2]>,
        moves: Vec<Mutation>,
    ) -> Result<String, Error> {
        let origin = match parent {
            Some(parent) => self.origin(parent)?,
            None => [0., 0.],
        };
        let at = at.map(|[x, y]| [x - origin[0], y - origin[1]]);
        let parent = parent.map(|parent| self.changes.id(parent));
        let mut batch = moves;
        let mut fragment = match piece {
            Piece::New(fragment) => fragment,
            Piece::Own(own) => {
                let id = self.changes.id(&own);
                let fragment = self
                    .editor
                    .document()
                    .capture(&id)
                    .ok_or_else(|| invalid(format!("Grida's editor doesn't have {own}")))?;
                batch.push(Mutation::Remove { id });
                Box::new(fragment)
            }
        };
        set_down(&mut fragment.node, at);
        let id = fragment.id.clone();
        batch.push(Mutation::Insert {
            parent,
            index,
            fragment,
        });
        if let Some([x, y]) = at {
            let set = PropPatch {
                position: Some((x, y)),
                ..PropPatch::default()
            };
            let set = Box::new(set);
            batch.push(Mutation::Patch {
                id: id.clone(),
                set,
            });
        }
        self.does(batch)?;
        let put = self.changes.name(&id);
        if self.is_placed_by_its_flow(&put) != at.is_none() {
            return Err(invalid(
                "the row or column overrides the requested position",
            ));
        }
        Ok(put)
    }

    pub fn lift(&mut self, id: &str, at: [f32; 2]) -> Result<(), Error> {
        self.opens(id)?;
        let parent = self.seen.parent(id).cloned();
        let own = self.changes.id(id);
        let index = self
            .children(parent.as_deref(), None)
            .iter()
            .position(|child| *child == own);
        let index = index.ok_or_else(|| invalid(format!("{id} cannot stand outside the box")))?;
        self.puts(
            Piece::Own(id.to_owned()),
            parent.as_ref(),
            index,
            Some(at),
            Vec::new(),
        )?;
        Ok(())
    }

    fn origin(&self, id: &str) -> Result<[f32; 2], Error> {
        let origin = self.seen.layout(id).and_then(|laid| laid.origin(id));
        origin.ok_or_else(|| {
            invalid(format!(
                "{id} is turned or scaled, and nothing is placed in such a node by its distance"
            ))
        })
    }

    /// Puts a piece down within a box, `x` and `y` from its corner, and moves nothing for it.
    pub fn within(
        &mut self,
        piece: Piece,
        parent: &str,
        [x, y]: [f32; 2],
    ) -> Result<String, Error> {
        let holds = matches!(
            self.seen.node(parent),
            Some(Node::Container(_) | Node::Tray(_))
        );
        if !holds {
            return Err(invalid(format!(
                "{parent} is no box, so nothing stands within it: place it beside {parent} instead"
            )));
        }
        let origin = self.origin(parent)?;
        let own = match &piece {
            Piece::New(_) => None,
            Piece::Own(id) => Some(id),
        };
        let index = self.children(Some(parent), own).len();
        let at = [origin[0] + x, origin[1] + y];
        self.puts(piece, Some(&parent.to_owned()), index, Some(at), Vec::new())
    }

    /// The editor's children of a node, or of the scene, but for one that is on its way elsewhere.
    fn children(&self, parent: Option<&str>, but: Option<&String>) -> Vec<Id> {
        let parent = parent.map(|parent| self.changes.id(parent));
        let but = but.map(|but| self.changes.id(but));
        let children = self.editor.document().children(parent.as_ref()).into_iter();
        children.filter(|id| Some(id) != but.as_ref()).collect()
    }

    /// The first screen in the free place under all others, or where the canvas begins.
    pub fn adds_a_screen(&mut self, screen: Fragment, apart: f32) -> Result<String, Error> {
        let roots: Vec<String> = self
            .children(None, None)
            .iter()
            .map(|id| self.name_of(id))
            .collect();
        let roots = roots.iter().filter_map(|id| self.seen.edges(id));
        let all = roots.reduce(|all, one| Edges {
            left: all.left.min(one.left),
            bottom: all.bottom.max(one.bottom),
            ..all
        });
        let at = all.map_or([0., 0.], |all| [all.left, all.bottom + apart]);
        let index = self.children(None, None).len();
        self.puts(
            Piece::New(Box::new(screen)),
            None,
            index,
            Some(at),
            Vec::new(),
        )
    }

    /// Puts a piece down beside another node, and has all that stands in its way make room.
    pub fn beside(
        &mut self,
        piece: Piece,
        size: [f32; 2],
        side: Side<'_>,
    ) -> Result<String, Error> {
        let Side {
            of: beside,
            way,
            is_before,
            gap,
            along,
        } = side;
        let parent = self.seen.parent(beside).cloned();
        let own = match &piece {
            Piece::New(_) => None,
            Piece::Own(id) => Some(id.clone()),
        };
        let children = self.children(parent.as_deref(), own.as_ref());
        let anchor_id = self.changes.id(beside);
        let anchor_index = children.iter().position(|id| *id == anchor_id);
        let index = anchor_index
            .ok_or_else(|| invalid(format!("{beside} has no place among these children")))?
            + usize::from(!is_before);
        if !self.seen.is_shown(beside) {
            return Err(invalid(format!("{beside} is not visible")));
        }
        if self.is_placed_by_its_flow(beside) {
            let above = self.above(parent.as_deref());
            let put = self.puts(piece, parent.as_ref(), index, None, Vec::new())?;
            self.spreads(above)?;
            let placed = |id: &str| {
                self.seen
                    .ink(id)
                    .map(|edges| way.faces(edges))
                    .ok_or_else(|| invalid(format!("{id} has no place in the row or column")))
            };
            let anchor = placed(beside)?;
            let stands = placed(&put)?;
            let apart = match is_before {
                true => anchor.top - stands.bottom,
                false => stands.top - anchor.bottom,
            };
            let offset = stands.left - start(along, anchor, stands.wide());
            let fits = (apart - gap).abs() <= HAIR && offset.abs() <= HAIR;
            if !fits {
                return Err(invalid(format!(
                    "the row or column holding {beside} fixes the gap and alignment; it cannot place this there"
                )));
            }
            return Ok(put);
        }
        let anchor = (self.seen.ink(beside))
            .ok_or_else(|| invalid(format!("{beside} has no place of its own on the canvas")))?;
        let [across, long] = match way {
            Way::Down => [size[0], size[1]],
            Way::Right => [size[1], size[0]],
        };
        let turned = way.faces(anchor);
        let start = start(along, turned, across);
        let after = |top: f32| Edges {
            left: start,
            top,
            right: start + across,
            bottom: top + long,
        };
        let (ids, stands) = self.standing(beside, own.as_ref(), way);
        let at = ids
            .iter()
            .position(|id| id == beside)
            .ok_or_else(|| invalid(format!("{beside} has no visible place beside these nodes")))?;
        let mut moved = vec![Moved::default(); stands.len()];
        let (is, put) = match is_before {
            false => {
                let is = after(turned.bottom + gap);
                (is, Some(Put { after: at, is, gap }))
            }
            true => {
                let free =
                    turned.top - self.ceiling(&stands, at, parent.as_deref(), after(0.), gap, way);
                let short = (long + gap - free).max(0.);
                if let Some(anchor) = moved.get_mut(at) {
                    anchor.by = short;
                }
                (after(turned.top + short - gap - long), None)
            }
        };
        let grows: Vec<bool> = ids
            .iter()
            .map(|id| way == Way::Down && self.can_grow(id))
            .collect();
        let moved = make_room(&stands, &grows, put, moved);
        let mut batch = self.moves(&ids, &moved, way)?;
        let is = way.faces(is);
        let above = self.above(parent.as_deref());
        if let (Way::Down, Some(parent)) = (way, &parent) {
            let now = (stands.iter().zip(&moved)).map(|(edges, moved)| Edges {
                top: edges.top + moved.by,
                bottom: edges.bottom + moved.by + moved.grown,
                ..*edges
            });
            let now: Vec<Edges> = now.chain([is]).collect();
            batch.extend(self.grows(parent, &ids, &stands, &now, gap));
        }
        let put = self.puts(
            piece,
            parent.as_ref(),
            index,
            Some([is.left, is.top]),
            batch,
        )?;
        self.spreads(above)?;
        Ok(put)
    }

    /// The nearest that what is put before another may begin at.
    fn ceiling(
        &self,
        stands: &[Edges],
        at: usize,
        parent: Option<&str>,
        put: Edges,
        gap: f32,
        way: Way,
    ) -> f32 {
        let own = stands[at];
        let round = stands.iter().enumerate();
        let round = round.filter(|(other, edges)| *other != at && edges.has(own));
        let mut round: Vec<Edges> = round.map(|(_, edges)| *edges).collect();
        let parent = parent.and_then(|parent| self.seen.edges(parent));
        round.extend(parent.map(|parent| way.faces(parent)));
        let inner = round
            .iter()
            .max_by(|one, other| one.top.total_cmp(&other.top));
        let first = inner.map(|round| {
            let within = stands.iter().filter(|edges| round.has(**edges));
            let first = within.fold(f32::INFINITY, |first, edges| first.min(edges.top));
            first.min(own.top)
        });
        let above = stands.iter().filter(|edges| {
            let is_before = edges.bottom <= own.top + HAIR && edges.top < own.top;
            is_before && edges.is_in_line_with(put)
        });
        let above = above.map(|edges| edges.bottom + (own.top - edges.bottom).min(gap));
        above.chain(first).fold(f32::NEG_INFINITY, f32::max)
    }

    /// Those that stand where a node does, each free to be moved, and how each stands.
    fn standing(&self, id: &str, but: Option<&String>, way: Way) -> (Vec<String>, Vec<Edges>) {
        let all = self.seen.beside(id).iter().filter(|id| Some(*id) != but);
        let shown = all.filter(|id| self.seen.is_shown(id) && !self.is_placed_by_its_flow(id));
        let stands = shown.filter_map(|id| {
            let edges = self.seen.ink(id)?;
            Some((id.clone(), way.faces(edges)))
        });
        stands.unzip()
    }

    fn can_grow(&self, id: &str) -> bool {
        self.editor
            .document()
            .node_size(&self.changes.id(id))
            .is_some()
    }

    fn moves(&self, ids: &[String], moved: &[Moved], way: Way) -> Result<Vec<Mutation>, Error> {
        let copy = self.editor.document();
        let mut batch = Vec::new();
        for (id, moved) in ids.iter().zip(moved) {
            let own = self.changes.id(id);
            let mut set = PropPatch::default();
            if moved.by != 0. {
                let (x, y) = copy.node_position(&own).ok_or_else(|| {
                    invalid(format!(
                        "{id} stands in the way, and Grida's editor can't move it"
                    ))
                })?;
                set.position = Some(match way {
                    Way::Down => (x, y + moved.by),
                    Way::Right => (x + moved.by, y),
                });
            }
            if let Some((wide, high)) = copy.node_size(&own).filter(|_| moved.grown != 0.) {
                set.size = Some(match way {
                    Way::Down => (None, Some(high + moved.grown)),
                    Way::Right => (Some(wide + moved.grown), None),
                });
            }
            let changed = set.position.is_some() || set.size.is_some();
            if changed {
                batch.push(self.patched(id, set));
            }
        }
        Ok(batch)
    }

    /// Has what holds `ids` grow for how they stand now, where its height is its own to say. What
    /// reached its lower edge reaches it still.
    fn grows(
        &self,
        parent: &str,
        ids: &[String],
        was: &[Edges],
        now: &[Edges],
        gap: f32,
    ) -> Vec<Mutation> {
        let copy = self.editor.document();
        let size = copy.node_size(&self.changes.id(parent));
        let (Some((_, high)), Some(of)) = (size, self.seen.edges(parent)) else {
            return Vec::new();
        };
        let within: Vec<Edges> = was
            .iter()
            .filter(|edges| of.has(**edges))
            .copied()
            .collect();
        let stands = (now.iter().enumerate())
            .filter(|(at, _)| was.get(*at).is_none_or(|edges| of.has(*edges)))
            .map(|(_, edges)| *edges);
        let stands: Vec<Edges> = stands.collect();
        // One that reaches down to its edge keeps no room under it, whatever stands beside.
        let short: Vec<Edges> = (within.iter())
            .filter(|edges| !(edges.top <= of.top + HAIR && edges.bottom >= of.bottom - HAIR))
            .copied()
            .collect();
        let grown = grown(of, &short, &stands, gap);
        if grown <= HAIR {
            return Vec::new();
        }
        let taller = |high: f32| PropPatch {
            size: Some((None, Some(high + grown))),
            ..PropPatch::default()
        };
        let reaching = ids
            .iter()
            .zip(was.iter().zip(now))
            .filter(|(_, (was, now))| {
                was == now && was.bottom >= of.bottom - HAIR && was.top <= of.top + HAIR
            });
        let reaching = reaching.filter_map(|(id, _)| {
            let (_, high) = copy.node_size(&self.changes.id(id))?;
            Some(self.patched(id, taller(high)))
        });
        reaching
            .chain([self.patched(parent, taller(high))])
            .collect()
    }

    /// What holds something, and what holds that, up to the canvas, each as it stands now.
    pub fn above(&self, from: Option<&str>) -> Vec<(String, Edges)> {
        from.into_iter()
            .flat_map(|id| self.seen.ancestors(id))
            .filter_map(|id| Some((id.to_owned(), self.seen.edges(id)?)))
            .collect()
    }

    /// Has each of `above`, from the innermost, that is higher or lower than it was move what stands
    /// under it, and what holds it grow or close up in turn.
    pub fn spreads(&mut self, above: Vec<(String, Edges)>) -> Result<(), Error> {
        for (id, was) in above {
            let Some(is) = self.seen.edges(&id) else {
                continue;
            };
            let grown = is.high() - was.high();
            if grown.abs() <= HAIR {
                break;
            }
            self.settles(&id, was, is, Way::Down)?;
        }
        Ok(())
    }

    /// Has what stands beside a node that was `was` give way to it or close up, and what holds them
    /// follow.
    pub fn settles(&mut self, id: &str, was: Edges, is: Edges, way: Way) -> Result<(), Error> {
        let (was, is) = (way.faces(was), way.faces(is));
        let by = is.high() - was.high();
        let is_free = by.abs() > HAIR && !self.is_placed_by_its_flow(id);
        if !is_free {
            return Ok(());
        }
        let (ids, mut stands) = self.standing(id, None, way);
        let Some(at) = ids.iter().position(|one| one == id) else {
            return Ok(());
        };
        stands[at] = was;
        let mut moved = vec![Moved::default(); stands.len()];
        if by > 0. {
            moved[at].grown = by;
            let grows: Vec<bool> = (ids.iter())
                .map(|one| way == Way::Down && one != id && self.can_grow(one))
                .collect();
            moved = make_room(&stands, &grows, None, moved);
        } else {
            let gone = Edges {
                top: is.bottom,
                ..was
            };
            let closed = close(&stands, gone, by);
            for (moved, by) in moved.iter_mut().zip(closed) {
                moved.by = by;
            }
        }
        let own = std::mem::take(&mut moved[at]);
        let mut batch = self.moves(&ids, &moved, way)?;
        moved[at] = own;
        let parent = self.seen.parent(id).cloned();
        if let (Way::Down, Some(parent)) = (way, &parent) {
            let now = (stands.iter().zip(&moved)).map(|(edges, moved)| Edges {
                top: edges.top + moved.by,
                bottom: edges.bottom + moved.by + moved.grown,
                ..*edges
            });
            let mut now: Vec<Edges> = now.collect();
            now[at] = is;
            batch.extend(match by > 0. {
                true => self.grows(parent, &ids, &stands, &now, 0.),
                false => self.shrinks(parent, &stands, &now),
            });
        }
        self.does(batch)
    }

    /// Has a box that ended right under the last of what stood in it end there still.
    fn shrinks(&self, parent: &str, was: &[Edges], now: &[Edges]) -> Vec<Mutation> {
        let size = self.editor.document().node_size(&self.changes.id(parent));
        let (Some((_, high)), Some(of)) = (size, self.seen.edges(parent)) else {
            return Vec::new();
        };
        let last = |all: &[Edges]| {
            all.iter()
                .fold(f32::MIN, |last, edges| last.max(edges.bottom))
        };
        let by = last(now) - last(was);
        let keeps_its_height = !is_snug(of, was) || now.is_empty() || by >= -HAIR;
        if keeps_its_height {
            return Vec::new();
        }
        let set = PropPatch {
            size: Some((None, Some(high + by))),
            ..PropPatch::default()
        };
        vec![self.patched(parent, set)]
    }

    /// Takes a node out and has what stood under it move up to where it stood.
    pub fn closes(&mut self, id: &str) -> Result<(), Error> {
        let above = self.above(self.seen.parent(id).map(String::as_str));
        let parent = self.seen.parent(id).cloned();
        let gone = self.seen.edges(id);
        let is_free = !self.is_placed_by_its_flow(id);
        let (ids, stands) = self.standing(id, Some(&id.to_owned()), Way::Down);
        self.removes(id)?;
        let up = gone.filter(|_| is_free).and_then(|gone| {
            let next = next_under(&stands, gone)?;
            Some((gone, gone.top - next))
        });
        if let Some((gone, up)) = up {
            let moved = close(&stands, gone, up).into_iter();
            let moved: Vec<Moved> = moved.map(|by| Moved { by, grown: 0. }).collect();
            let mut batch = self.moves(&ids, &moved, Way::Down)?;
            if let Some(parent) = &parent {
                let now = (stands.iter().zip(&moved)).map(|(edges, moved)| Edges {
                    top: edges.top + moved.by,
                    bottom: edges.bottom + moved.by,
                    ..*edges
                });
                let now: Vec<Edges> = now.collect();
                let was: Vec<Edges> = stands.iter().copied().chain([gone]).collect();
                batch.extend(self.shrinks(parent, &was, &now));
            }
            self.does(batch)?;
        }
        self.spreads(above)
    }
}
