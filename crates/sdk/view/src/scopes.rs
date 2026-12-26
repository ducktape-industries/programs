//! What draws a view's tree: its root, and in it each memo, part and child entity, is a scope. A
//! scope is lowered by itself and stands until something it was drawn from moves. It holds what its
//! own lowering took and read, and names the scopes inside it, so a frame lowers the outermost scopes
//! that are due and nothing around or beside them. Lowered again it is another scope at the same
//! place: the scopes inside that still stand go on in it, and what it alone held is let go of once
//! the frame is lowered. One that outlasts its deps, since what they name next is not read yet, stands
//! with all in it as it was drawn, whatever moves, and is lowered anew once it no longer does.
use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::{Rc, Weak};

use gpui::{Pixels, Size};

use crate::context::AppState;
use crate::element::AnyElement;
use crate::measured::Read;
use crate::memo::MemoId;
use crate::{App, ListState, Window, slots, wire};

/// One lowering of a scope: the number of the journal its routes are in.
pub(crate) type ScopeId = u64;

pub(crate) type Path = Vec<wire::ElementIdWire>;

/// Where a scope stands: the path around it, the row it is of a list, and its name there.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Place {
    pub path: Path,
    pub row: Option<usize>,
    pub id: MemoId,
}

impl Place {
    /// The path of `node`, which is lowered here.
    pub fn path_of(&self, node: &wire::Node) -> Path {
        let mut path = self.path.clone();
        path.extend(wire::identity::segment(node.identity().cloned(), self.row));
        path
    }
}

type Build = dyn Fn(&mut Window, &mut App) -> AnyElement;

/// How a scope is drawn: `build`'s element, kept while `deps` compare equal. `draws` is the entity
/// `build` runs on, which it does not keep alive.
pub(crate) struct Recipe {
    pub deps: Box<dyn Any>,
    pub same: fn(&dyn Any, &dyn Any) -> bool,
    /// Whether what was drawn with the first deps stands though the second ones are asked for.
    pub outlasts: fn(&dyn Any, &dyn Any) -> bool,
    pub by_deps: Vec<u64>,
    pub draws: Option<Weak<dyn Any>>,
    pub build: Box<Build>,
}

/// What lies in a subtree beside its nodes and lives as long as it does: the presses marked dense,
/// the lists drawn, what a child entity in it does on Back, with how deep it is drawn, and whether a
/// piece in it was given commands, which stand in one frame alone.
#[derive(Clone, Default)]
pub(crate) struct Held {
    pub dense: Vec<Path>,
    pub lists: Vec<ListState>,
    pub uniform_lists: Vec<Path>,
    pub back: Option<(usize, u32)>,
    pub commands: bool,
}

impl Held {
    pub fn offers_back(&mut self, offered: Option<(usize, u32)>) {
        let deepest = self.back.map(|(depth, _)| depth);
        if offered.map(|(depth, _)| depth) >= deepest {
            self.back = offered;
        }
    }
}

pub(crate) struct Scope {
    pub place: Rc<Place>,
    /// None for the root, which the driver draws.
    pub recipe: Option<Rc<Recipe>>,
    /// The entities it is drawn inside, the one that draws it last.
    pub entities: Vec<u64>,
    pub around: Option<ScopeId>,
    pub inside: Vec<ScopeId>,
    /// Its node without what lies in it, which stands for it in a tree that keeps it.
    pub shell: wire::Node,
    pub journal: slots::Journal,
    pub reads: Vec<Read>,
    pub held: Held,
    /// The render it was lowered in.
    pub render: u64,
}

impl Scope {
    fn is_gone(&self) -> bool {
        let drawn = self
            .recipe
            .iter()
            .filter_map(|recipe| recipe.draws.as_ref());
        { drawn }.any(|entity| entity.strong_count() == 0)
    }

    fn name_of(&self, entity: u64) -> &'static str {
        let mut read = self.reads.iter().filter_map(Read::entity);
        let read = read.find(|(id, _)| *id == entity);
        read.map_or("what it read", |(_, name)| name)
    }

    fn stands_as_it_moves(&self, entity: u64) -> bool {
        (self.reads.iter()).all(|read| read.stands_as_it_moves(entity))
    }

    fn shows_rows(&self) -> bool {
        (self.reads.iter()).any(|read| matches!(read, Read::Rows(_)))
    }

    fn tells_time(&self) -> bool {
        (self.reads.iter()).any(|read| matches!(read, Read::Time(_)))
    }

    fn stands_at_time(&self, now: Option<u64>) -> bool {
        (self.reads.iter()).all(|read| read.stands_at_time(now))
    }
}

/// Why a frame lowered a scope anew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    New,
    Deps,
    Moved(&'static str),
    Rows,
    Time,
    Size,
    Commands,
    Outlasted,
    Everything,
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::New => f.write_str("new"),
            Self::Deps => f.write_str("its deps moved"),
            Self::Moved(entity) => write!(f, "{entity} moved"),
            Self::Rows => f.write_str("its list's rows moved"),
            Self::Time => f.write_str("the time it tells reads otherwise"),
            Self::Size => f.write_str("the size it follows moved"),
            Self::Commands => f.write_str("the commands it carried were told"),
            Self::Outlasted => f.write_str("it stood while the next was read"),
            Self::Everything => f.write_str("everything is drawn anew"),
        }
    }
}

/// What a frame has to lower: the whole tree where the view's own drawing is due, else the
/// outermost scopes that are.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Due {
    Whole,
    Scopes(Vec<ScopeId>),
}

/// A scope a frame kept, by the path of its node, which stands in the frame's tree as its shell.
pub(crate) struct Hit {
    pub path: Path,
    pub id: MemoId,
}

#[derive(Default)]
pub(crate) struct Scopes {
    live: HashMap<ScopeId, Scope>,
    at: HashMap<Rc<Place>, ScopeId>,
    root: Option<ScopeId>,
    // The scopes that read each entity or asked something of it, those that show a list's rows, those
    // that tell something of the time, and those that do something on Back.
    readers: BTreeSet<(u64, ScopeId)>,
    showing: BTreeSet<ScopeId>,
    telling: BTreeSet<ScopeId>,
    backs: BTreeSet<ScopeId>,
    // The scopes that stand though their deps moved.
    outlasting: BTreeSet<ScopeId>,
    // What moved since the last frame: the entities that notified, the scopes something else named,
    // and whether it is what every scope may read.
    moved: BTreeSet<u64>,
    marked: BTreeMap<ScopeId, Why>,
    everything: bool,
    // The frame being lowered: the scopes due in it and those around them, whether it lowers each of
    // them anew, and those another took the place of.
    due: HashMap<ScopeId, Why>,
    draws_everything: bool,
    leaving: Vec<ScopeId>,
    // A debug build lowers again what the frame of this render did not lower.
    checks: Option<u64>,
    // Whether the last frame lowered the view whole, what it lowered anew, and what it kept, in the
    // order it reached them.
    pub whole: bool,
    pub anew: Vec<(MemoId, Why)>,
    pub kept: Vec<MemoId>,
    pub hits: Vec<Hit>,
}

impl Scopes {
    /// Something any scope may read changed: every one is lowered again.
    pub fn everything_moved(&mut self) {
        self.everything = true;
    }

    /// The view's own drawing is due, whatever it read.
    pub fn root_moved(&mut self) {
        self.marked.extend(self.root.map(|root| (root, Why::Rows)));
    }

    pub fn entity_moved(&mut self, entity: u64) {
        self.moved.insert(entity);
    }

    /// The entity notified since the last frame.
    pub fn has_moved(&self, entity: u64) -> bool {
        self.moved.contains(&entity)
    }

    /// The scopes drawn from `size` are due where they do not stand at it, and those of `listed`,
    /// some of whose rows do not.
    pub fn resized(&mut self, size: Size<Pixels>, listed: Vec<ScopeId>) {
        let moved = self.live.iter().filter(|(_, scope)| {
            let mut reads = scope.reads.iter();
            !reads.all(|read| read.stands_at(size))
        });
        let moved = moved.map(|(id, _)| *id).chain(listed);
        self.marked.extend(moved.map(|id| (id, Why::Size)));
    }

    /// The scopes that tell something of the chain's time are due where it reads otherwise at `now`.
    /// Whether any is.
    pub fn time_moved(&mut self, now: u64) -> bool {
        let telling = self.telling.iter();
        let due = telling.filter(|id| !self.live[id].stands_at_time(Some(now)));
        let due: Vec<_> = due.map(|id| (*id, Why::Time)).collect();
        let some_are = !due.is_empty();
        self.marked.extend(due);
        some_are
    }

    pub fn root(&self) -> Option<ScopeId> {
        self.root
    }

    pub fn get(&self, id: ScopeId) -> &Scope {
        &self.live[&id]
    }

    pub fn is_live(&self, id: ScopeId) -> bool {
        self.live.contains_key(&id)
    }

    pub fn at(&self, place: &Place) -> Option<ScopeId> {
        self.at.get(place).copied()
    }

    pub fn reads(&self) -> impl Iterator<Item = &Read> {
        self.live.values().flat_map(|scope| &scope.reads)
    }

    pub fn dense(&self) -> Vec<Path> {
        let dense = self.live.values().flat_map(|scope| &scope.held.dense);
        dense.cloned().collect()
    }

    pub fn styles_mut(&mut self, visit: &mut dyn FnMut(&mut wire::StyleId)) {
        for scope in self.live.values_mut() {
            scope.shell.for_each_mut(&mut |node| node.styles_mut(visit));
            scope.reads.iter().for_each(|read| read.styles_mut(visit));
        }
    }

    /// Begins a frame: what is due in it, by all that moved since the last.
    pub fn falls_due(&mut self, app: &AppState) -> Due {
        self.due.clear();
        self.draws_everything = std::mem::take(&mut self.everything);
        let marked = std::mem::take(&mut self.marked);
        let Some(root) = self.root.filter(|_| !self.draws_everything) else {
            return Due::Whole;
        };
        let readers = self.moved.iter().flat_map(|entity| {
            let readers = self.readers.range((*entity, 0)..=(*entity, ScopeId::MAX));
            let due = readers.filter(|(entity, id)| !self.live[id].stands_as_it_moves(*entity));
            due.map(|(entity, id)| (*id, Why::Moved(self.live[id].name_of(*entity))))
        });
        let rows = (self.showing.iter())
            .filter(|id| {
                let mut reads = self.live[id].reads.iter();
                !reads.all(|read| read.rows_stand(app))
            })
            .map(|id| (*id, Why::Rows));
        let marked = marked.into_iter().filter(|(id, _)| self.is_live(*id));
        let moved = readers.chain(rows).chain(marked);
        let moved: Vec<(ScopeId, Why)> = { moved }
            .filter(|(id, _)| !self.is_in_what_outlasts(*id))
            .collect();
        let mut drawn = BTreeSet::new();
        for (mut id, why) in moved {
            self.due.entry(id).or_insert(why);
            while let Some(around) = self.drawn_with(id) {
                id = around;
                self.due.entry(id).or_insert(why);
            }
            drawn.insert(id);
        }
        let mut outermost = Vec::new();
        for id in &drawn {
            let why = self.due[id];
            let mut lies_in_another = false;
            let mut around = self.live[id].around;
            while let Some(at) = around {
                lies_in_another |= drawn.contains(&at);
                self.due.entry(at).or_insert(why);
                around = self.live[&at].around;
            }
            if !lies_in_another {
                outermost.push(*id);
            }
        }
        match outermost.contains(&root) {
            true => Due::Whole,
            false => Due::Scopes(outermost),
        }
    }

    /// The scope around `id` that is lowered in its place: where its entity is gone, or its node is
    /// that one's node too.
    fn drawn_with(&self, id: ScopeId) -> Option<ScopeId> {
        let scope = &self.live[&id];
        let around = scope.around?;
        let outer = &self.live[&around];
        let is_one_node = (scope.place.path == outer.place.path)
            & (scope.place.row == outer.place.row)
            & (scope.shell.identity() == outer.shell.identity());
        (scope.is_gone() | is_one_node).then_some(around)
    }

    /// Whether the scope is one that outlasts its deps or lies in one.
    pub fn is_in_what_outlasts(&self, id: ScopeId) -> bool {
        let mut around = std::iter::successors(Some(id), |id| self.live.get(id)?.around);
        !self.outlasting.is_empty() && around.any(|id| self.outlasting.contains(&id))
    }

    /// Whether the scope outlasts its deps where `recipe` is asked for in its place.
    pub fn outlasts(&self, id: ScopeId, recipe: &Recipe) -> bool {
        let was = self.live[&id].recipe.as_ref();
        let was = was.filter(|_| !self.draws_everything);
        was.is_some_and(|was| (recipe.outlasts)(&*was.deps, &*recipe.deps))
    }

    /// Why the scope `last` at a place the frame reached is lowered anew there, None where it stands.
    pub fn why_anew(&self, last: Option<ScopeId>, recipe: &Recipe) -> Option<Why> {
        let Some(last) = last else {
            return Some(Why::New);
        };
        if self.outlasts(last, recipe) {
            return None;
        }
        let scope = &self.live[&last];
        let was = scope.recipe.as_ref().map(|recipe| &*recipe.deps);
        if !was.is_some_and(|was| (recipe.same)(was, &*recipe.deps)) {
            return Some(Why::Deps);
        }
        if self.is_in_what_outlasts(last) {
            return Some(Why::Outlasted);
        }
        match self.checks {
            Some(render) => (scope.render != render).then_some(Why::Everything),
            None if self.draws_everything => Some(Why::Everything),
            None => self.due.get(&last).copied(),
        }
    }

    /// The frame begins to be lowered.
    pub fn begins(&mut self, due: &Due) {
        self.whole = *due == Due::Whole;
        self.anew.clear();
        self.kept.clear();
        self.hits.clear();
    }

    /// A debug build lowers again what the frame of `render` did not, None once it has.
    pub fn checks(&mut self, render: Option<u64>) {
        self.checks = render;
    }

    pub fn is_checked(&self) -> bool {
        self.checks.is_some()
    }

    pub fn lowers(&mut self, id: &MemoId, why: Why) {
        if self.checks.is_none() {
            self.anew.push((id.clone(), why));
        }
    }

    /// The scope is lowered with nothing around it: where it stands, how it is drawn and inside which
    /// entities, and the path its node has now.
    pub fn lowers_alone(&mut self, id: ScopeId) -> (Rc<Place>, Rc<Recipe>, Vec<u64>, Path) {
        let why = self.due.get(&id).copied().unwrap_or(Why::Everything);
        let scope = &self.live[&id];
        let recipe = scope.recipe.clone();
        let recipe = recipe.expect("the view is lowered whole");
        let (place, path) = (scope.place.clone(), scope.place.path_of(&scope.shell));
        let entities = scope.entities.clone();
        self.lowers(&place.id, why);
        (place, recipe, entities, path)
    }

    /// The scope goes on in `around`, which is being lowered, where its shell stands for it. Lowered
    /// again by itself, it is drawn as `around` says now; one that outlasts its deps is not, and
    /// keeps those it was drawn with.
    pub fn goes_on_in(&mut self, id: ScopeId, around: ScopeId, recipe: Recipe) -> wire::Node {
        let outlasts = self.outlasts(id, &recipe);
        let scope = self.live.get_mut(&id).expect("a scope that stands");
        scope.around = Some(around);
        match outlasts {
            true => drop(self.outlasting.insert(id)),
            false => scope.recipe = Some(Rc::new(recipe)),
        }
        let hit = Hit {
            path: scope.place.path_of(&scope.shell),
            id: scope.place.id.clone(),
        };
        if self.checks.is_none() {
            self.kept.push(hit.id.clone());
        }
        self.hits.push(hit);
        scope.shell.clone()
    }

    /// `scope` was lowered as `id`: it takes the place of the one that stood there, and lies in
    /// what that one lay in where it was lowered alone.
    pub fn stands(&mut self, id: ScopeId, mut scope: Scope) {
        if let Some(last) = self.at.insert(scope.place.clone(), id) {
            if scope.around.is_none() {
                scope.around = self.live[&last].around;
                let outer = scope.around.and_then(|around| self.live.get_mut(&around));
                let mut inside = outer.into_iter().flat_map(|outer| &mut outer.inside);
                if let Some(at) = inside.find(|inner| **inner == last) {
                    *at = id;
                }
            }
            self.leaving.push(last);
        }
        if scope.recipe.is_none() {
            self.root = Some(id);
        }
        let entities = scope.reads.iter().filter_map(Read::entity);
        self.readers
            .extend(entities.map(|(entity, _)| (entity, id)));
        if scope.shows_rows() {
            self.showing.insert(id);
        }
        if scope.tells_time() {
            self.telling.insert(id);
        }
        if scope.held.back.is_some() {
            self.backs.insert(id);
        }
        if scope.held.commands {
            self.marked.insert(id, Why::Commands);
        }
        self.live.insert(id, scope);
    }

    /// The frame is lowered: every scope that does not stand in it, for what it held to be let go of.
    pub fn settles(&mut self) -> Vec<(ScopeId, Scope)> {
        self.moved.clear();
        let mut gone = Vec::new();
        while let Some(id) = self.leaving.pop() {
            let Some(scope) = self.live.remove(&id) else {
                continue;
            };
            let live = &self.live;
            let left = scope.inside.iter().filter(|inner| {
                let inner = live.get(inner);
                inner.is_some_and(|inner| inner.around == Some(id))
            });
            self.leaving.extend(left);
            if self.at.get(&scope.place) == Some(&id) {
                self.at.remove(&scope.place);
            }
            for (entity, _) in scope.reads.iter().filter_map(Read::entity) {
                self.readers.remove(&(entity, id));
            }
            self.showing.remove(&id);
            self.telling.remove(&id);
            self.backs.remove(&id);
            self.outlasting.remove(&id);
            gone.push((id, scope));
        }
        gone
    }

    /// What Back does where a child entity answers it: the one drawn deepest, the later of two.
    pub fn back(&self) -> Option<u32> {
        let offered = self.backs.iter().filter_map(|id| {
            let (depth, back) = self.live[id].held.back?;
            Some((depth, self.order_of(*id), back))
        });
        { offered }.max().map(|(_, _, back)| back)
    }

    fn order_of(&self, id: ScopeId) -> Vec<usize> {
        let mut order = Vec::new();
        let mut at = id;
        while let Some(around) = self.live[&at].around {
            let inside = &self.live[&around].inside;
            order.extend(inside.iter().position(|inner| *inner == at));
            at = around;
        }
        order.reverse();
        order
    }
}
