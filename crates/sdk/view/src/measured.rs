//! What a view's last tree took from the size it is laid out in: each answer `App::measure` gave
//! while the tree was built, and each part of a node that follows the size by itself. A new size
//! is put to these alone: an answer that moved draws, a part that moved goes to the host alone,
//! and one that moved is found by its path, whatever else the tree holds.
use std::cell::{Cell, RefCell};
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
}

impl Read {
    pub fn stands(&self, size: Size<Pixels>) -> bool {
        match self {
            Self::Answer(stands) => stands(size),
            Self::Follower(_) => false,
        }
    }
}

#[derive(Default)]
pub(crate) struct Measured {
    asked: Cell<Size<Pixels>>,
    tree: RefCell<Vec<Read>>,
    open: RefCell<Vec<Vec<Read>>>,
}

impl Measured {
    pub fn open(&self) {
        self.open.borrow_mut().push(Vec::new());
    }

    pub fn close(&self) -> Vec<Read> {
        let reads = self.open.borrow_mut().pop().expect("its own reads");
        self.again(&reads);
        reads
    }

    pub fn again(&self, reads: &[Read]) {
        if let Some(open) = self.open.borrow_mut().last_mut() {
            open.extend(reads.iter().cloned());
        }
    }

    pub fn answer<T: PartialEq + Clone + 'static>(
        &self,
        size: Size<Pixels>,
        of: impl Fn(Size<Pixels>) -> T + 'static,
    ) -> T {
        let answer = of(size);
        if let Some(open) = self.open.borrow_mut().last_mut() {
            let kept = answer.clone();
            open.push(Read::Answer(Rc::new(move |size| of(size) == kept)));
        }
        answer
    }

    pub fn follow(&self, path: &[wire::ElementIdWire], part: Part, at: PartAt) {
        if let Some(open) = self.open.borrow_mut().last_mut() {
            let (path, last) = (path.to_vec(), Cell::new(part));
            open.push(Read::Follower(Rc::new(Follower { path, at, last })));
        }
    }

    pub fn built(&self, size: Size<Pixels>, tree: Vec<Read>) {
        self.asked.set(size);
        *self.tree.borrow_mut() = tree;
    }

    pub fn moves_to(&self, size: Size<Pixels>) -> bool {
        self.asked.replace(size) != size
    }

    pub fn answers_stand(&self, size: Size<Pixels>) -> bool {
        self.tree.borrow().iter().all(|read| match read {
            Read::Answer(stands) => stands(size),
            Read::Follower(_) => true,
        })
    }

    pub fn moved(&self, size: Size<Pixels>, app: &AppState) -> Vec<Moved> {
        let tree = self.tree.borrow();
        let followers = tree.iter().filter_map(|read| match read {
            Read::Follower(follower) => Some(follower),
            Read::Answer(_) => None,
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

    pub fn styles_mut(&self, visit: &mut dyn FnMut(&mut wire::StyleId)) {
        for read in self.tree.borrow().iter() {
            if let Read::Follower(follower) = read
                && let Part::Style(mut style) = follower.last.get()
            {
                visit(&mut style);
                follower.last.set(Part::Style(style));
            }
        }
    }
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

    fn finish_style(style: &mut StyleRefinement, rem: Pixels) {
        E::finish_style(style, rem);
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        let Self { mut element, of } = *self;
        assert!(
            element.id().is_some(),
            "an element fitted to the pane has an id"
        );
        let base = element.style().clone();
        let rem = lowering.rem_size();
        let fit = move |size| {
            let mut style = of(size, base.clone());
            E::finish_style(&mut style, rem);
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
            Box::new(move |size, app| Part::Style(app.styles.borrow_mut().intern(&fit(size)))),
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
