//! View-side GPUI-shaped authoring.
//!
//! The fluent style methods are the real `gpui::Styled` implementation. The
//! element and interaction traits are deliberately local: native GPUI
//! elements require a native layout arena, window, and application, none of
//! which exists in a wasm view. Lowering turns this small recipe into wire
//! data once per frame.

use crate::interactivity::{EventListener, InteractiveElement as _, Interactivity};
use crate::kept_rows::Stood;
use crate::measured::Read;
use crate::memo::Why;
use crate::{App, Window, slots, wire};
use gpui::{
    Display, ElementId, ListHorizontalSizingBehavior, ListSizingBehavior, Overflow, ScrollStrategy,
    SharedString, StyleRefinement, Styled,
};
use std::any::Any;
use std::borrow::Cow;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

/// A view element that can be lowered by the driver.
///
/// This is intentionally a view-side boundary with the same name as GPUI's
/// native trait. GPUI's real `Element` requires native layout and paint state;
/// a wasm view has neither, so lowering is the only operation it can perform.
pub trait Element: 'static + IntoElement {
    fn id(&self) -> Option<ElementId> {
        None
    }

    #[doc(hidden)]
    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node;

    #[doc(hidden)]
    fn defers(&self) -> bool {
        false
    }

    #[doc(hidden)]
    fn finish_style(_: &mut StyleRefinement, _: gpui::Pixels, _: bool) {}

    #[doc(hidden)]
    fn into_any(self) -> AnyElement {
        AnyElement(Box::new(self))
    }
}

/// A value that can be converted into a view element recipe.
pub trait IntoElement: Sized {
    type Element: Element;

    fn into_element(self) -> Self::Element;

    fn into_any_element(self) -> AnyElement {
        self.into_element().into_any()
    }
}

trait ElementObject {
    fn id(&self) -> Option<ElementId>;
    fn defers(&self) -> bool;
    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node;
}

impl<T: Element> ElementObject for T {
    fn id(&self) -> Option<ElementId> {
        Element::id(self)
    }

    fn defers(&self) -> bool {
        Element::defers(self)
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        Element::lower(self, lowering)
    }
}

/// A type-erased view element, used for conditional children and components.
pub struct AnyElement(Box<dyn ElementObject>);

impl Element for AnyElement {
    fn id(&self) -> Option<ElementId> {
        self.0.id()
    }

    fn defers(&self) -> bool {
        self.0.defers()
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        self.0.lower(lowering)
    }

    fn into_any(self) -> AnyElement {
        self
    }
}

impl IntoElement for AnyElement {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }

    fn into_any_element(self) -> AnyElement {
        self
    }
}

impl gpui::prelude::FluentBuilder for AnyElement {}

/// The explicit lowering context for one driver frame. Every element is
/// filed by the host's own rule ([`wire::identity`]), so the path a route,
/// a list or a tooltip is keyed by here is the path the host files the
/// node under. Lowering claims nothing: whether two ids meet is the host's
/// to say, and its sanitizer says it of every frame, a test's too.
pub struct Lowering<'a> {
    window: &'a mut Window,
    app: &'a mut App,
    authored_path: Vec<wire::ElementIdWire>,
    row: Option<usize>,
    is_a_row: bool,
    lists: Vec<(crate::ListState, Vec<wire::ElementIdWire>)>,
    lowered: usize,
    entities: Vec<u64>,
    within: Vec<Vec<crate::memo::Key>>,
    tooltip: bool,
    row_stands: bool,
    child_back: Option<(usize, u32)>,
}

pub(crate) fn wire_id(id: ElementId) -> wire::ElementIdWire {
    wire::ElementIdWire::from_gpui(id)
        .expect("element ID must be portable across the view boundary")
}

impl<'a> Lowering<'a> {
    pub(crate) fn rem_size(&self) -> gpui::Pixels {
        self.window.rem_size()
    }
    pub(crate) fn new(window: &'a mut Window, app: &'a mut App) -> Self {
        slots::begin_lowering(&app.inner.slots, None);
        app.inner.dense.borrow_mut().clear();
        Self {
            window,
            app,
            authored_path: Vec::new(),
            row: None,
            is_a_row: false,
            lists: Vec::new(),
            lowered: 0,
            entities: Vec::new(),
            within: Vec::new(),
            tooltip: false,
            row_stands: false,
            child_back: None,
        }
    }

    pub(crate) fn within_tooltip(window: &'a mut Window, app: &'a mut App, request: u32) -> Self {
        slots::begin_lowering(&app.inner.slots, Some(request));
        Self {
            window,
            app,
            authored_path: Vec::new(),
            row: None,
            is_a_row: false,
            lists: Vec::new(),
            lowered: 0,
            entities: Vec::new(),
            within: Vec::new(),
            tooltip: true,
            row_stands: false,
            child_back: None,
        }
    }

    pub(crate) fn lowered(&self) -> usize {
        self.lowered
    }

    pub(crate) fn lists(&self) -> Vec<crate::ListState> {
        self.lists.iter().map(|(state, _)| state.clone()).collect()
    }

    pub(crate) fn entity(
        &mut self,
        entity: u64,
        lower: impl FnOnce(&mut Self) -> wire::Node,
    ) -> wire::Node {
        let parents = self.entities.len();
        if let Some(&parent) = self.entities.last() {
            let mut memos = self.app.inner.memos.borrow_mut();
            memos.parents.insert(entity, parent);
        }
        self.entities.push(entity);
        let mut node = lower(self);
        self.entities.pop();
        let is_a_child = parents > 0;
        if is_a_child {
            self.take_child_back(parents, entity, &mut node);
        }
        node
    }

    fn take_child_back(&mut self, depth: usize, entity: u64, node: &mut wire::Node) {
        let Some(back) = node
            .interactivity_mut()
            .and_then(|interactivity| interactivity.on_back.take())
        else {
            return;
        };
        self.take_child_back_from_its_check(entity);
        self.offers_back((depth, back));
    }

    fn offers_back(&mut self, (depth, back): (usize, u32)) {
        let is_the_deepest = self.child_back.is_none_or(|(deepest, _)| depth >= deepest);
        if is_the_deepest {
            self.child_back = Some((depth, back));
        }
    }

    fn take_child_back_from_its_check(&mut self, entity: u64) {
        let mut memos = self.app.inner.memos.borrow_mut();
        let kept = crate::memo::MemoId::Entity(entity);
        let check = memos
            .hits
            .iter_mut()
            .rev()
            .find(|hit| hit.id == kept)
            .and_then(|hit| hit.check.as_mut())
            .and_then(wire::Node::interactivity_mut);
        if let Some(interactivity) = check {
            interactivity.on_back = None;
        }
    }

    pub(crate) fn child_back(&self) -> Option<u32> {
        self.child_back.map(|(_, back)| back)
    }

    pub(crate) fn memo(&mut self, memo: crate::memo::Memo) -> wire::Node {
        let crate::memo::Memo {
            id,
            deps,
            same,
            by_deps,
            build,
        } = memo;
        if self.tooltip | self.row_stands {
            let element = build(self.window, self.app);
            return self.lower_element(element);
        }
        let key = crate::memo::Key {
            path: self.authored_path.clone(),
            row: self.row,
            id,
        };
        let (kept, frame) = {
            let mut memos = self.app.inner.memos.borrow_mut();
            (memos.entries.remove(&key), memos.frame)
        };
        let stands = kept.ok_or(Why::New).and_then(|kept| {
            if !same(&*kept.deps, &*deps) {
                return Err(Why::Deps);
            }
            let app = &self.app.inner;
            let mut reads = (kept.reads.iter())
                .filter(|read| !matches!(read, Read::State { id, .. } if by_deps.contains(id)));
            match reads.find_map(|read| read.moved_in(app)) {
                Some(why) => Err(why),
                None => Ok(kept),
            }
        });
        if let Ok(kept) = &stands {
            debug_assert!(
                kept.seen != frame,
                "two memos at {key:?}: give each its own id"
            );
        }
        let checks = self.app.inner.drawing.checks();
        let stands = stands.and_then(|kept| {
            let is_routed = checks || slots::replay(self.slots(), &kept.journal);
            is_routed.then_some(kept).ok_or(Why::Routes)
        });
        let entry = match stands {
            Ok(entry) => entry,
            Err(why) => {
                let anew = (key.id.clone(), why);
                self.app.inner.memos.borrow_mut().anew.push(anew);
                return self.lower_anew(key, deps, build, frame);
            }
        };
        let mut path = key.path.clone();
        path.extend(wire::identity::segment(
            entry.shell.identity().cloned(),
            key.row,
        ));
        let id = key.id.clone();
        let (shell, check) = match checks {
            true => {
                let inside = !self.within.is_empty();
                let node = self.lower_anew(key, deps, build, frame);
                match inside {
                    true => (node.clone(), Some(node)),
                    false => (entry.shell, Some(node)),
                }
            }
            false => {
                self.row.take();
                let dense = entry.dense.iter().cloned();
                self.app.inner.dense.borrow_mut().extend(dense);
                self.lists.extend(entry.lists.iter().cloned());
                let shell = entry.shell.clone();
                if let Some(open) = self.within.last_mut() {
                    open.push(key.clone());
                    open.extend(entry.within.iter().cloned());
                }
                self.app.inner.measured.again(&entry.reads);
                let mut memos = self.app.inner.memos.borrow_mut();
                memos.keeps(&key, &entry.within);
                let entry = crate::memo::Entry {
                    seen: frame,
                    ..entry
                };
                memos.entries.insert(key, entry);
                (shell, None)
            }
        };
        let mut memos = self.app.inner.memos.borrow_mut();
        memos.kept.push(id.clone());
        memos.hits.push(crate::memo::Hit { path, id, check });
        shell
    }

    fn lower_anew(
        &mut self,
        key: crate::memo::Key,
        deps: Box<dyn std::any::Any>,
        build: crate::memo::Build,
        frame: u64,
    ) -> wire::Node {
        let dense_from = self.app.inner.dense.borrow().len();
        let lists_from = self.lists.len();
        self.within.push(Vec::new());
        slots::begin_journal(self.slots());
        self.app.inner.measured.open();
        let render = self.app.renders();
        let kept_from = (self.app.inner.memos.borrow_mut()).lowers(key.clone(), render);
        let around = self.app.inner.kept_from.replace(kept_from);
        let element = build(self.window, self.app);
        let mut node = self.lower_element(element);
        self.app.inner.kept_from.set(around);
        let journal = slots::end_journal(self.slots());
        let reads = self.app.inner.measured.close();
        let within = self.within.pop().expect("its own memos");
        if let Some(open) = self.within.last_mut() {
            open.push(key.clone());
            open.extend(within.iter().cloned());
        }
        assert!(
            node.identity().is_some() || key.row.is_some(),
            "memo {} lowers to a node with no id: give the element it builds one",
            key.id
        );
        let dense = self.app.inner.dense.borrow()[dense_from..].to_vec();
        let shell = crate::memo::shell(&mut node);
        let entry = crate::memo::Entry {
            deps,
            shell,
            journal,
            dense,
            lists: self.lists[lists_from..].to_vec(),
            seen: frame,
            within,
            reads,
        };
        self.app.inner.memos.borrow_mut().entries.insert(key, entry);
        node
    }

    pub(crate) fn slots(&self) -> &slots::Context {
        &self.app.inner.slots
    }

    pub(crate) fn touch(&self) -> bool {
        self.app.touch()
    }

    pub(crate) fn theme(&self) -> crate::Theme {
        *self.app.global::<crate::Theme>()
    }

    pub(crate) fn style(&self, style: &StyleRefinement) -> wire::StyleId {
        self.app.inner.style(style)
    }

    pub(crate) fn no_style(&self) -> wire::StyleId {
        self.app.inner.styles.borrow_mut().intern_empty()
    }

    pub(crate) fn parts(&mut self) -> (&mut Window, &mut App) {
        (self.window, self.app)
    }

    pub(crate) fn render_once(&mut self, component: impl RenderOnce) -> wire::Node {
        let element = component.render(self.window, self.app).into_element();
        self.lower_element(element)
    }

    pub(crate) fn lower<E: IntoElement>(&mut self, element: E) -> wire::Node {
        self.lower_element(element.into_element())
    }

    pub(crate) fn lower_element<E: Element>(&mut self, element: E) -> wire::Node {
        let defers = element.defers();
        let row = if defers { None } else { self.row.take() };
        self.is_a_row = row.is_some();
        self.lowered += usize::from(!defers);
        let segment = wire::identity::segment(element.id().map(wire_id), row);
        let entered = segment.is_some();
        if let Some(segment) = segment {
            slots::enter_scope(&self.app.inner.slots, segment.clone());
            self.authored_path.push(segment);
        }
        let node = element.into_any().0.lower(self);
        debug_assert!(
            defers
                || wire::identity::segment(node.identity().cloned(), row).as_ref()
                    == entered.then(|| self.authored_path.last()).flatten(),
            "an element is filed as the host files the node it lowers to"
        );
        if entered {
            self.authored_path.pop();
            slots::leave_scope(&self.app.inner.slots);
        }
        node
    }

    pub(crate) fn lower_row<E: Element>(&mut self, index: usize, element: E) -> wire::Node {
        self.row = Some(index);
        let node = self.lower_element(element);
        debug_assert!(self.row.is_none(), "a row lowers to a node");
        node
    }

    /// Whether what it lowers is drawn by the view itself, kept by no memo around it.
    pub(crate) fn is_in_no_memo(&self) -> bool {
        self.within.is_empty() & !self.tooltip & !self.row_stands
    }

    /// Row `index` of a list whose rows stand, last lowered in the render `since`: the row, not
    /// what is in it, is what is kept.
    pub(crate) fn lower_row_to_stand(
        &mut self,
        index: usize,
        since: Option<u64>,
        build: impl FnOnce(&mut Window, &mut App) -> AnyElement,
    ) -> (wire::Node, Stood) {
        let inner = self.app.inner.clone();
        let dense_from = inner.dense.borrow().len();
        let lists_from = self.lists.len();
        let back_around = self.child_back.take();
        let kept_from_around = inner.kept_from.replace(since);
        slots::begin_journal(&inner.slots);
        inner.measured.open();
        self.row_stands = true;
        let element = build(self.window, self.app);
        let node = self.lower_row(index, element);
        self.row_stands = false;
        assert!(
            node.identity().is_some(),
            "row {index} of {:?} stands with no id: a row moves, and its number with it",
            self.authored_path
        );
        let drawer = self.drawn_by();
        let reads = inner.measured.close_apart().into_iter();
        let (fitted, watched) = reads
            .filter(|read| !read.is_the_state_of(drawer))
            .partition(Read::follows_the_size);
        let mut journal = slots::end_journal(&inner.slots);
        slots::stand(&inner.slots, &mut journal);
        inner.kept_from.set(kept_from_around);
        let back = std::mem::replace(&mut self.child_back, back_around);
        let stood = Stood {
            journal,
            dense: inner.dense.borrow_mut().split_off(dense_from),
            lists: self.lists.split_off(lists_from),
            watched,
            fitted,
            back,
            render: self.app.renders(),
        };
        (node, stood)
    }

    /// A row that stands is in this frame too, lowered in it or not.
    pub(crate) fn row_stands_with(&mut self, stood: &Stood) {
        let mut dense = self.app.inner.dense.borrow_mut();
        dense.extend(stood.dense.iter().cloned());
        drop(dense);
        self.lists.extend(stood.lists.iter().cloned());
        if let Some(back) = stood.back {
            self.offers_back(back);
        }
    }

    pub(crate) fn draws_list(&mut self, state: &crate::ListState) {
        if let Some((_, first)) = self.lists.iter().find(|(drawn, _)| drawn.is(state)) {
            panic!(
                "one ListState drawn by two lists: {first:?} and {:?}; each list takes a state \
                 of its own",
                self.authored_path
            );
        }
        self.lists.push((state.clone(), self.authored_path.clone()));
        self.shows(state.stands_as_drawn());
    }

    pub(crate) fn shows(&self, stand: impl Fn(&crate::context::AppState) -> bool + 'static) {
        self.app.inner.measured.shows(stand);
    }

    pub(crate) fn drawn_by(&self) -> Option<u64> {
        self.entities.last().copied()
    }

    pub(crate) fn current_path(&self) -> &[wire::ElementIdWire] {
        &self.authored_path
    }

    pub(crate) fn viewport(&self) -> gpui::Size<gpui::Pixels> {
        self.app.inner.viewport.get()
    }

    pub(crate) fn follow(&self, part: crate::measured::Part, at: crate::measured::PartAt) {
        (self.app.inner.measured).follow(&self.authored_path, part, at);
    }

    pub(crate) fn mark_dense(&self) {
        self.app
            .inner
            .dense
            .borrow_mut()
            .push(self.authored_path.clone());
    }

    pub(crate) fn own_id(&self) -> wire::ElementIdWire {
        self.authored_path
            .last()
            .cloned()
            .expect("an identified element lowers inside its authored scope")
    }

    pub(crate) fn route<A: 'static>(
        &self,
        kind: slots::Kind,
        listener: impl Fn(&A, &mut Window, &mut App) + 'static,
    ) -> u32 {
        slots::route(&self.app.inner.slots, kind, listener)
    }

    pub(crate) fn hold(&self, held: Rc<dyn Any>) {
        slots::hold(&self.app.inner.slots, held);
    }

    pub(crate) fn picture(&self, bytes: impl AsRef<[u8]>) -> (u64, Option<Vec<u8>>) {
        slots::picture(&self.app.inner.slots, bytes)
    }

    pub(crate) fn image(&self, image: &std::sync::Arc<gpui::Image>) -> (u64, Option<Vec<u8>>) {
        slots::image(&self.app.inner.slots, image)
    }

    pub(crate) fn tooltip(&self, build: slots::TooltipBuilder) -> u32 {
        slots::tooltip(&self.app.inner.slots, build)
    }

    pub(crate) fn rich_text_tooltip(&self, build: slots::RichTextTooltipBuilder) -> u32 {
        slots::rich_text_tooltip(&self.app.inner.slots, build)
    }
}

/// A view container backed by a real GPUI style refinement.
#[derive(Default)]
pub struct Div {
    pub(crate) interactivity: Box<Interactivity>,
    children: Vec<AnyElement>,
}

impl Styled for Div {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.interactivity.base_style
    }
}

/// A list lays each row out as a tree of its own, where only a block is as wide as the list: a
/// flex or a grid is as wide as its words.
fn fill_the_list(style: &mut StyleRefinement) {
    let is_a_block = matches!(style.display, None | Some(Display::Block));
    if !is_a_block & style.size.width.is_none() {
        style.size.width = Some(gpui::relative(1.).into());
    }
}

impl Element for Div {
    fn id(&self) -> Option<ElementId> {
        self.interactivity.id.clone()
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        let Self {
            mut interactivity,
            children,
        } = *self;
        let id = interactivity.id.as_ref().map(|_| lowering.own_id());
        if id.is_some() {
            let (rem, touch) = (lowering.rem_size(), lowering.touch());
            Self::finish_style(&mut interactivity.base_style, rem, touch);
        }
        if lowering.is_a_row {
            fill_the_list(&mut interactivity.base_style);
        }
        let style = lowering.style(&interactivity.base_style);
        let wire_interactivity = interactivity.into_wire(lowering);
        let children = children
            .into_iter()
            .map(|child| lowering.lower_element(child))
            .collect();
        wire::Node::Container(crate::wire::ContainerNode {
            id,
            style,
            interactivity: wire_interactivity,
            children,
        })
    }

    fn finish_style(style: &mut StyleRefinement, rem: gpui::Pixels, touch: bool) {
        use gpui::DefiniteLength;
        let scrolls_down = style.overflow.y == Some(Overflow::Scroll);
        if !scrolls_down {
            return;
        }
        let bar = crate::design::bar_room(touch);
        let right = &mut style.padding.right;
        match right {
            _ if touch => {}
            Some(DefiniteLength::Absolute(inset)) if inset.to_pixels(rem) >= bar => {}
            _ => *right = Some(bar.into()),
        }
    }
}

impl IntoElement for Div {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl gpui::prelude::FluentBuilder for Div {}

impl crate::Stateful<Div> {
    pub(crate) fn behind(mut self, child: impl IntoElement) -> Self {
        self.element.children.insert(0, child.into_any_element());
        self
    }
}

/// Construct an empty view container.
pub fn div() -> Div {
    Div::default()
}

/// A text field the host's editing engine owns, shown as the host's native
/// one-line field, bound to a [`TextField`](crate::TextField) of the view:
/// the host adopts the field's text when its generation moves, and whenever
/// the host's text moves it lands in the field and the view renders. Its
/// label is what assistive technology calls it: a field has one from birth.
/// An element given with `token` is drawn wherever a token of that id
/// stands in the text, in place of its words: the text, its caret and its
/// edits stay the host's, and it takes no room of a line but its width.
/// It is filed under that id, so what two of them hold may share ids.
/// Only for a host whose
/// [`Hosted::draws_field_tokens`](crate::methods::Hosted::draws_field_tokens):
/// an older one holds no children of a field.
pub struct Input {
    id: ElementId,
    multiline: bool,
    field: crate::TextField,
    placeholder: String,
    options: Box<wire::InputOptions>,
    secure: bool,
    claims: Vec<wire::KeyClaim>,
    edge_claims: Vec<wire::EdgeClaim>,
    style: Box<StyleRefinement>,
    on_change: Option<EventListener<wire::TextChange>>,
    on_key: Option<EventListener<gpui::KeyDownEvent>>,
    on_submit: Option<EventListener<()>>,
    quiet: bool,
    language: Option<String>,
    over_text: Box<OverText>,
}

/// What a view lays over a field's text of its own accord: a find's matches, and what is drawn in
/// place of tokens, by token id.
#[derive(Default)]
struct OverText {
    found: Vec<wire::TextMark>,
    drawn: Vec<(String, AnyElement)>,
}

impl Input {
    /// A field over `field`: `Input::new("name", &self.name, "Your name")`.
    /// What is typed lands in `field`, read with
    /// [`text()`](crate::TextField::text), and renders the view, with no
    /// listener written for it.
    pub fn new(
        id: impl Into<ElementId>,
        field: &crate::TextField,
        label: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            multiline: false,
            field: field.clone(),
            placeholder: String::new(),
            options: Box::new(wire::InputOptions {
                label: label.into(),
                text_input: wire::TextInput {
                    autocorrect: true,
                    autocapitalize: wire::Autocapitalize::Sentences,
                    suggestions: true,
                    ..Default::default()
                },
                ..Default::default()
            }),
            secure: false,
            claims: Vec::new(),
            edge_claims: Vec::new(),
            style: Box::default(),
            on_change: None,
            on_key: None,
            on_submit: None,
            quiet: false,
            language: None,
            over_text: Box::default(),
        }
    }

    pub(crate) fn name(&self) -> &ElementId {
        &self.id
    }

    /// For a view that draws nothing of the text but what the host shows:
    /// a change lands in the field without rendering the view, which renders
    /// only where its `on_change` listener notifies.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    pub fn caret_only(mut self) -> Self {
        self.options.caret_only = true;
        self
    }

    pub fn walks(mut self, list: impl Into<ElementId>) -> Self {
        self.options.walks = Some(wire_id(list.into()));
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.options.description = Some(description.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.options.disabled = disabled;
        self
    }

    /// The value is wrong; [`Self::description`] says why.
    pub fn invalid(mut self, invalid: gpui::accesskit::Invalid) -> Self {
        self.options.invalid = Some(invalid);
        self
    }

    pub fn required(mut self, required: bool) -> Self {
        self.options.required = required;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.options.read_only = read_only;
        self
    }

    pub fn secure(mut self, secure: bool) -> Self {
        self.secure = secure;
        self
    }

    pub fn autocorrect(mut self, autocorrect: bool) -> Self {
        self.options.text_input.autocorrect = autocorrect;
        self
    }
    pub fn autocapitalize(mut self, autocapitalize: gpui::Autocapitalize) -> Self {
        self.options.text_input.autocapitalize = autocapitalize.into();
        self
    }
    /// The keyboard may offer words and spellcheck.
    pub fn suggestions(mut self, suggestions: bool) -> Self {
        self.options.text_input.suggestions = suggestions;
        self
    }
    /// The label of the keyboard's confirm key (`Go`, `Send`, `Search`);
    /// pressing it is still input: a many-line field's Return inserts a
    /// newline whatever the label, and the view's Send button sends.
    pub fn input_action(mut self, action: gpui::TextInputAction) -> Self {
        self.options.text_input.input_action = action.into();
        self
    }
    /// The keyboard that opens: numbers for a member number, a URL
    /// keyboard for an address.
    pub fn virtual_keyboard(mut self, keyboard: gpui::VirtualKeyboard) -> Self {
        self.options.text_input.virtual_keyboard = keyboard.into();
        self
    }

    /// Hears the host's text whenever it moves: typed, pasted, undone, or
    /// an asked-for edit landed. For a view that does more on a change than
    /// keep the text: the bound field already holds the change, and the
    /// view already renders unless the field is [`quiet`](Self::quiet),
    /// when the listener runs.
    pub fn on_change(
        mut self,
        listener: impl Fn(&wire::TextChange, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(listener));
        self
    }

    /// Enter in a one-line field.
    pub fn on_submit(mut self, listener: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Box::new(listener));
        self
    }

    /// A key the view hears on `on_key` instead of the engine: the arrows
    /// of a filter field over a list. The engine's own keys — Backspace,
    /// Delete, Tab, undo and redo — cannot be claimed.
    pub fn claim(mut self, claim: wire::KeyClaim) -> Self {
        self.claims.push(claim);
        self
    }

    pub fn claims(mut self, claims: impl IntoIterator<Item = wire::KeyClaim>) -> Self {
        self.claims.extend(claims);
        self
    }

    pub fn claim_at(mut self, edge: wire::Edge, claim: wire::KeyClaim) -> Self {
        self.edge_claims.push(wire::EdgeClaim { claim, edge });
        self
    }

    pub fn found(mut self, spans: impl IntoIterator<Item = (wire::TextRange, bool)>) -> Self {
        let marks = spans.into_iter().map(|(range, current)| wire::TextMark {
            range,
            mark: wire::Mark::Found { current },
        });
        self.over_text.found.extend(marks);
        self
    }

    pub fn token(mut self, id: impl Into<String>, drawn: crate::Div) -> Self {
        let id = id.into();
        let filed_under_it = drawn.id(ElementId::Name(id.clone().into()));
        (self.over_text.drawn).push((id, filed_under_it.into_any_element()));
        self
    }

    /// Hears every claimed key as the host receives it, text untouched.
    pub fn on_key(
        mut self,
        listener: impl Fn(&gpui::KeyDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_key = Some(Box::new(listener));
        self
    }
}

impl Styled for Input {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Element for Input {
    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        let this = *self;
        let id = wire_id(this.id);
        let field = this.field.state().clone();
        crate::text::lowered_generation(field.generation);
        let (bound, heard, quiet) = (this.field, this.on_change, this.quiet);
        let drawn_by = lowering.drawn_by();
        let on_change = Some(lowering.route(
            slots::Kind::Change,
            move |change: &wire::TextChange, window: &mut Window, app: &mut App| {
                bound.apply(change);
                match drawn_by {
                    Some(entity) if !quiet => app.notified(entity),
                    None if !quiet => app.notify(),
                    Some(_) | None => {}
                }
                if let Some(heard) = &heard {
                    heard(change, window, app);
                }
            },
        ));
        let on_key = this
            .on_key
            .map(|listener| lowering.route(slots::Kind::Key, listener));
        let on_submit = this
            .on_submit
            .map(|listener| lowering.route(slots::Kind::Submit, listener));
        let claims = this.claims;
        debug_assert!(
            !claims.iter().any(wire::KeyClaim::engine_owned),
            "Backspace, Delete, Tab and the undo chords are the engine's: the host refuses a claim on them"
        );
        let edge_claims = this.edge_claims;
        debug_assert!(
            wire::validate_edge_claims(&edge_claims).is_ok(),
            "an engine's key is claimable only at the edge where the engine has nothing to do"
        );
        let (drawn_tokens, children): (Vec<_>, Vec<_>) = (this.over_text.drawn.into_iter())
            .map(|(id, element)| (id, lowering.lower_element(element)))
            .unzip();
        wire::Node::Field {
            id,
            multiline: this.multiline,
            marks: (field.marks.into_iter())
                .chain(this.over_text.found)
                .collect(),
            conceal: field.conceal.into(),
            edge_claims: edge_claims.into(),
            value: field.text,
            cursor: field.cursor,
            generation: field.generation,
            revision: field.revision,
            tokens: field.tokens.into(),
            claims: claims.into(),
            options: this.options,
            placeholder: this.placeholder,
            secure: this.secure,
            on_change,
            on_key,
            on_submit,
            style: lowering.style(&this.style),
            language: this.language,
            drawn_tokens: drawn_tokens.into(),
            children,
        }
    }
}

impl IntoElement for Input {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl gpui::prelude::FluentBuilder for Input {}

/// The many-line [`Input`]: the host's native text area over a
/// [`TextField`](crate::TextField). Enter is a new line unless the view
/// claims it; a claimed key reaches `on_key` instead of editing.
pub struct Textarea(pub(crate) Input);

impl Textarea {
    pub fn new(
        id: impl Into<ElementId>,
        field: &crate::TextField,
        label: impl Into<String>,
    ) -> Self {
        let mut input = Input::new(id, field, label);
        input.multiline = true;
        Self(input)
    }

    pub fn placeholder(self, placeholder: impl Into<String>) -> Self {
        Self(self.0.placeholder(placeholder))
    }

    pub fn language(self, language: impl Into<String>) -> Self {
        Self(self.0.language(language))
    }

    pub fn read_only(self, read_only: bool) -> Self {
        Self(self.0.read_only(read_only))
    }

    pub fn token(self, id: impl Into<String>, drawn: crate::Div) -> Self {
        Self(self.0.token(id, drawn))
    }

    /// See [`Input::quiet`].
    pub fn quiet(self) -> Self {
        Self(self.0.quiet())
    }

    pub fn caret_only(self) -> Self {
        Self(self.0.caret_only())
    }

    pub fn walks(self, list: impl Into<ElementId>) -> Self {
        Self(self.0.walks(list))
    }

    /// See [`Input::description`].
    pub fn description(self, description: impl Into<String>) -> Self {
        Self(self.0.description(description))
    }

    /// See [`Input::disabled`].
    pub fn disabled(self, disabled: bool) -> Self {
        Self(self.0.disabled(disabled))
    }

    pub fn required(self, required: bool) -> Self {
        Self(self.0.required(required))
    }

    /// See [`Input::invalid`].
    pub fn invalid(self, invalid: gpui::accesskit::Invalid) -> Self {
        Self(self.0.invalid(invalid))
    }

    /// See [`Input::autocorrect`].
    pub fn autocorrect(self, autocorrect: bool) -> Self {
        Self(self.0.autocorrect(autocorrect))
    }
    /// See [`Input::autocapitalize`].
    pub fn autocapitalize(self, autocapitalize: gpui::Autocapitalize) -> Self {
        Self(self.0.autocapitalize(autocapitalize))
    }
    /// See [`Input::suggestions`].
    pub fn suggestions(self, suggestions: bool) -> Self {
        Self(self.0.suggestions(suggestions))
    }
    /// See [`Input::input_action`]: `Send` labels the key; the view's
    /// button sends.
    pub fn input_action(self, action: gpui::TextInputAction) -> Self {
        Self(self.0.input_action(action))
    }
    /// See [`Input::virtual_keyboard`].
    pub fn virtual_keyboard(self, keyboard: gpui::VirtualKeyboard) -> Self {
        Self(self.0.virtual_keyboard(keyboard))
    }

    /// See [`Input::claim`].
    pub fn claim(self, claim: wire::KeyClaim) -> Self {
        Self(self.0.claim(claim))
    }

    pub fn claim_at(self, edge: wire::Edge, claim: wire::KeyClaim) -> Self {
        Self(self.0.claim_at(edge, claim))
    }

    pub fn claims(self, claims: impl IntoIterator<Item = wire::KeyClaim>) -> Self {
        Self(self.0.claims(claims))
    }

    pub fn found(self, spans: impl IntoIterator<Item = (wire::TextRange, bool)>) -> Self {
        Self(self.0.found(spans))
    }

    /// See [`Input::on_change`].
    pub fn on_change(
        self,
        listener: impl Fn(&wire::TextChange, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self(self.0.on_change(listener))
    }

    /// See [`Input::on_key`].
    pub fn on_key(
        self,
        listener: impl Fn(&gpui::KeyDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self(self.0.on_key(listener))
    }
}

impl Styled for Textarea {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.0.style
    }
}

impl Element for Textarea {
    fn id(&self) -> Option<ElementId> {
        Element::id(&self.0)
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        Element::lower(Box::new(self.0), lowering)
    }
}

impl IntoElement for Textarea {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl gpui::prelude::FluentBuilder for Textarea {}

/// Add children to an element recipe.
pub trait ParentElement {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>);

    fn child(mut self, child: impl IntoElement) -> Self
    where
        Self: Sized,
    {
        self.extend(std::iter::once(child.into_any_element()));
        self
    }

    fn children(mut self, children: impl IntoIterator<Item = impl IntoElement>) -> Self
    where
        Self: Sized,
    {
        self.extend(children.into_iter().map(IntoElement::into_any_element));
        self
    }
}

impl ParentElement for Div {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Element for SharedString {
    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        wire::Node::Text(crate::wire::TextNode {
            id: None,
            style: lowering.no_style(),
            content: self.to_string(),
            transform: None,
        })
    }
}

pub(crate) struct Capitals(pub(crate) SharedString);

impl Element for Capitals {
    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        wire::Node::Text(crate::wire::TextNode {
            id: None,
            style: lowering.no_style(),
            content: self.0.to_string(),
            transform: Some(crate::wire::TextTransform::Uppercase),
        })
    }
}

impl IntoElement for Capitals {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for &'static str {
    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        lowering.lower((*self).to_owned())
    }
}

impl IntoElement for String {
    type Element = SharedString;

    fn into_element(self) -> Self::Element {
        self.into()
    }
}

impl IntoElement for &'static str {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl IntoElement for SharedString {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl IntoElement for Cow<'static, str> {
    type Element = SharedString;

    fn into_element(self) -> Self::Element {
        self.into()
    }
}

/// A one-shot component with the same call shape as GPUI's `RenderOnce`.
pub trait RenderOnce: 'static {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement;
}

mod uniform_list;
pub(crate) use uniform_list::UniformLists;
pub use uniform_list::{UniformList, UniformListScrollHandle, uniform_list};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod ancestry_tests;

#[cfg(test)]
mod bar_gutter_tests {
    use super::*;
    use crate::prelude::*;
    use gpui::px;

    #[test]
    fn a_scroller_keeps_its_right_edge_for_the_bar() {
        let bar = crate::design::bar_room(false);
        let mut inset = crate::div().id("s").overflow_y_scroll().p(px(8.));
        let mut style = inset.style().clone();
        Div::finish_style(&mut style, px(16.), false);
        assert_eq!(style.padding.right, Some(bar.into()));
        assert_eq!(
            style.padding.left,
            Some(px(8.).into()),
            "only the bar's edge"
        );
        let mut wide = crate::div().id("s").overflow_y_scroll().pr(px(24.));
        let mut style = wide.style().clone();
        Div::finish_style(&mut style, px(16.), false);
        assert_eq!(style.padding.right, Some(px(24.).into()));
        let mut still = crate::div().p(px(8.));
        let mut style = still.style().clone();
        Div::finish_style(&mut style, px(16.), false);
        assert_eq!(
            style.padding.right,
            Some(px(8.).into()),
            "no scroll, no bar"
        );
    }

    #[test]
    fn a_scroller_under_a_finger_is_as_wide_as_its_page() {
        let mut inset = crate::div().id("s").overflow_y_scroll().p(px(8.));
        let mut bare = crate::div().id("s").overflow_y_scroll();
        for (scroller, right) in [(&mut inset, Some(px(8.).into())), (&mut bare, None)] {
            let mut style = scroller.style().clone();
            Div::finish_style(&mut style, px(16.), true);
            assert_eq!(style.padding.right, right);
        }
    }

    #[test]
    fn a_rem_inset_is_measured_at_the_windows_root() {
        let bar = crate::design::bar_room(false);
        let mut rem = crate::div().id("s").overflow_y_scroll().pr(crate::Rems(1.));
        let mut style = rem.style().clone();
        Div::finish_style(&mut style, px(16.), false);
        assert_eq!(style.padding.right, Some(crate::Rems(1.).into()));
        let mut style = rem.style().clone();
        Div::finish_style(&mut style, px(f32::from(bar) / 2.), false);
        assert_eq!(
            style.padding.right,
            Some(bar.into()),
            "half the bar at a small root"
        );
    }
}
