//! What each scope of a view's last tree was drawn from: each answer `App::measure` gave while it was
//! built, each part of a node that follows the size by itself, each answer `App::timed` gave of the
//! chain's time, each entity its render read, each thing it asked of one (`Entity::tells`), and the
//! rows each list in it showed. A new size is put to the first two alone: an answer that moved draws,
//! a part that moved goes to the host alone, and one that moved is found by its path, whatever else
//! the tree holds. A scope is kept while all it was drawn from stands.
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::{Pixels, Size, StyleRefinement};

use crate::context::AppState;
use crate::element::{Element, IntoElement, Lowering};
use crate::{ElementId, Styled, wire};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Part {
    Hold(Option<wire::ResizeHold>),
    Style(wire::StyleId),
}

impl Part {
    fn put(self, node: &mut wire::Node) {
        match (self, node) {
            (Self::Hold(held), wire::Node::ResizeHandle { hold, .. }) => *hold = held,
            (Self::Hold(_), _) => {}
            (Self::Style(style), node) => {
                let mut own = true;
                node.styles_mut(&mut |id| {
                    if std::mem::take(&mut own) {
                        *id = style;
                    }
                });
            }
        }
    }
}

pub(crate) type PartAt = Box<dyn Fn(Size<Pixels>, &AppState) -> Part>;

pub(crate) struct Follower {
    path: Vec<wire::ElementIdWire>,
    at: PartAt,
    last: Cell<Part>,
}

pub(crate) struct Moved {
    follower: Rc<Follower>,
    part: Part,
}

#[derive(Clone)]
pub(crate) enum Read {
    Answer(Rc<dyn Fn(Size<Pixels>) -> bool>),
    Follower(Rc<Follower>),
    State {
        id: u64,
        of: &'static str,
    },
    Told {
        id: u64,
        of: &'static str,
        stands: Rc<dyn Fn() -> bool>,
    },
    Time(Rc<dyn Fn(Option<u64>) -> bool>),
    Rows(Rc<dyn Fn(&AppState) -> bool>),
}

impl Read {
    pub fn follows_the_size(&self) -> bool {
        matches!(self, Self::Answer(_) | Self::Follower(_))
    }

    pub fn is_the_state_of(&self, entity: Option<u64>) -> bool {
        matches!(self, Self::State { id, .. } if Some(*id) == entity)
    }

    /// The entity it was read from, and what that one is.
    pub fn entity(&self) -> Option<(u64, &'static str)> {
        match self {
            Self::State { id, of } | Self::Told { id, of, .. } => Some((*id, of)),
            Self::Answer(_) | Self::Follower(_) | Self::Time(_) | Self::Rows(_) => None,
        }
    }

    /// Whether it stands though `entity` notified: it is of another, or was one thing asked of it that
    /// it answers as it did.
    pub fn stands_as_it_moves(&self, entity: u64) -> bool {
        match self {
            Self::State { id, .. } => *id != entity,
            Self::Told { id, stands, .. } => *id != entity || stands(),
            Self::Answer(_) | Self::Follower(_) | Self::Time(_) | Self::Rows(_) => true,
        }
    }

    pub fn stands_at(&self, size: Size<Pixels>) -> bool {
        match self {
            Self::Answer(stands) => stands(size),
            Self::Follower(_) => false,
            Self::State { .. } | Self::Told { .. } | Self::Time(_) | Self::Rows(_) => true,
        }
    }

    pub fn answer_stands_at(&self, size: Size<Pixels>) -> bool {
        match self {
            Self::Answer(stands) => stands(size),
            Self::Follower(_)
            | Self::State { .. }
            | Self::Told { .. }
            | Self::Time(_)
            | Self::Rows(_) => true,
        }
    }

    pub fn rows_stand(&self, app: &AppState) -> bool {
        match self {
            Self::Rows(stand) => stand(app),
            Self::Answer(_)
            | Self::Follower(_)
            | Self::State { .. }
            | Self::Told { .. }
            | Self::Time(_) => true,
        }
    }

    pub fn stands_at_time(&self, now: Option<u64>) -> bool {
        match self {
            Self::Time(stands) => stands(now),
            Self::Answer(_)
            | Self::Follower(_)
            | Self::State { .. }
            | Self::Told { .. }
            | Self::Rows(_) => true,
        }
    }

    pub fn styles_mut(&self, visit: &mut dyn FnMut(&mut wire::StyleId)) {
        if let Self::Follower(follower) = self
            && let Part::Style(mut style) = follower.last.get()
        {
            visit(&mut style);
            follower.last.set(Part::Style(style));
        }
    }

    /// Whether it moved since the last frame, a size apart.
    pub fn has_moved_in(&self, app: &AppState) -> bool {
        match self {
            Self::State { id, .. } => app.scopes.borrow().has_moved(*id),
            Self::Told { id, stands, .. } => app.scopes.borrow().has_moved(*id) && !stands(),
            Self::Rows(stand) => !stand(app),
            Self::Time(stands) => !stands(app.time.get()),
            Self::Answer(_) | Self::Follower(_) => false,
        }
    }
}

#[derive(Default)]
struct Open {
    reads: Vec<Read>,
    states: BTreeSet<u64>,
}

impl Open {
    fn note(&mut self, read: Read) {
        let is_known = match &read {
            Read::State { id, .. } => !self.states.insert(*id),
            Read::Answer(_)
            | Read::Follower(_)
            | Read::Told { .. }
            | Read::Time(_)
            | Read::Rows(_) => false,
        };
        if !is_known {
            self.reads.push(read);
        }
    }
}

#[derive(Default)]
pub(crate) struct Measured {
    asked: Cell<Size<Pixels>>,
    open: RefCell<Vec<Open>>,
}

impl Measured {
    pub fn open(&self) {
        self.open.borrow_mut().push(Open::default());
    }

    pub fn close(&self) -> Vec<Read> {
        let Open { reads, .. } = self.open.borrow_mut().pop().expect("its own reads");
        reads
    }

    /// Runs `look`, whose reads are none of the draw's: a debug build's own look at the state.
    #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
    pub fn aside<T>(&self, look: impl FnOnce() -> T) -> T {
        self.open();
        let seen = look();
        self.open.borrow_mut().pop();
        seen
    }

    /// The view reads what a row that stands was drawn from.
    pub fn again(&self, reads: &[Read]) {
        if let Some(open) = self.open.borrow_mut().last_mut() {
            for read in reads {
                open.note(read.clone());
            }
        }
    }

    fn note(&self, read: impl FnOnce() -> Read) {
        if let Some(open) = self.open.borrow_mut().last_mut() {
            open.note(read());
        }
    }

    pub fn reads(&self, id: u64, of: &'static str) {
        self.note(|| Read::State { id, of });
    }

    pub fn told(&self, id: u64, of: &'static str, stands: impl Fn() -> bool + 'static) {
        let stands = Rc::new(stands);
        self.note(|| Read::Told { id, of, stands });
    }

    pub fn shows(&self, stand: impl Fn(&AppState) -> bool + 'static) {
        self.note(|| Read::Rows(Rc::new(stand)));
    }

    pub fn answer<T: PartialEq + Clone + 'static>(
        &self,
        size: Size<Pixels>,
        of: impl Fn(Size<Pixels>) -> T + 'static,
    ) -> T {
        let answer = of(size);
        let kept = answer.clone();
        self.note(|| Read::Answer(Rc::new(move |size| of(size) == kept)));
        answer
    }

    pub fn at_time<T: PartialEq + Clone + 'static>(
        &self,
        now: Option<u64>,
        of: impl Fn(u64) -> T + 'static,
    ) -> Option<T> {
        let answer = now.map(&of);
        let kept = answer.clone();
        self.note(|| Read::Time(Rc::new(move |now| now.map(&of) == kept)));
        answer
    }

    pub fn follow(&self, path: &[wire::ElementIdWire], part: Part, at: PartAt) {
        let (path, last) = (path.to_vec(), Cell::new(part));
        self.note(|| Read::Follower(Rc::new(Follower { path, at, last })));
    }

    pub fn moves_to(&self, size: Size<Pixels>) -> bool {
        self.asked.replace(size) != size
    }
}

/// The parts of `reads` a new size moves, each with what it is there.
pub(crate) fn moved<'a>(
    reads: impl Iterator<Item = &'a Read>,
    size: Size<Pixels>,
    app: &AppState,
) -> Vec<Moved> {
    let followers = reads.filter_map(|read| match read {
        Read::Follower(follower) => Some(follower),
        Read::Answer(_)
        | Read::State { .. }
        | Read::Told { .. }
        | Read::Time(_)
        | Read::Rows(_) => None,
    });
    followers
        .filter_map(|follower| {
            let part = (follower.at)(size, app);
            let moved = follower.last.replace(part) != part;
            let follower = follower.clone();
            moved.then_some(Moved { follower, part })
        })
        .collect()
}

pub(crate) fn put(moved: &[Moved], root: &mut wire::Node) -> (Vec<wire::Patch>, u64) {
    let targets = (moved.iter().enumerate())
        .map(|(index, moved)| (moved.follower.path.as_slice(), index))
        .collect();
    let crate::memo::Found { at, looked } = crate::memo::find_all(root, &targets);
    let mut found: Vec<(Vec<u32>, usize)> = at.into_iter().collect();
    found.sort_unstable();
    let mut patches = Vec::new();
    for (path, index) in found {
        let node = crate::memo::at_mut(root, &path).expect("a node just found");
        let own = &moved[index].follower.path;
        for moved in moved.iter().filter(|moved| moved.follower.path == *own) {
            moved.part.put(node);
        }
        let node = crate::memo::shell(node);
        patches.push(wire::Patch::Props { path, node });
    }
    (patches, looked)
}

pub struct Fitted<E> {
    element: E,
    of: Box<dyn Fn(Size<Pixels>, StyleRefinement) -> StyleRefinement>,
}

pub fn fitted<E: IntoElement>(
    element: E,
    of: impl Fn(Size<Pixels>, StyleRefinement) -> StyleRefinement + 'static,
) -> Fitted<E::Element>
where
    E::Element: Styled,
{
    Fitted {
        element: element.into_element(),
        of: Box::new(of),
    }
}

impl<E: Element + Styled> Element for Fitted<E> {
    fn id(&self) -> Option<ElementId> {
        self.element.id()
    }

    fn finish_style(style: &mut StyleRefinement, rem: Pixels, touch: bool) {
        E::finish_style(style, rem, touch);
    }

    fn shows_a_hand_where_it_answers(&mut self, touch: bool) {
        self.element.shows_a_hand_where_it_answers(touch);
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        let Self { mut element, of } = *self;
        assert!(
            element.id().is_some(),
            "an element fitted to the pane has an id"
        );
        let (rem, touch) = (lowering.rem_size(), lowering.touch());
        element.shows_a_hand_where_it_answers(touch);
        let base = element.style().clone();
        let fit = move |size| {
            let mut style = of(size, base.clone());
            E::finish_style(&mut style, rem, touch);
            style
        };
        *element.style() = fit(lowering.viewport());
        let style = lowering.style(element.style());
        let node = Box::new(element).lower(lowering);
        assert_eq!(
            node.style(),
            Some(style),
            "an element fitted to the pane lowers the style it was given"
        );
        lowering.follow(
            Part::Style(style),
            Box::new(move |size, app| Part::Style(app.style(&fit(size)))),
        );
        node
    }
}

impl<E: Element + Styled> IntoElement for Fitted<E> {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl<E: Styled> Styled for Fitted<E> {
    fn style(&mut self) -> &mut StyleRefinement {
        self.element.style()
    }
}

impl<E: Element + Styled> gpui::prelude::FluentBuilder for Fitted<E> {}
