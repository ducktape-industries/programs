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
use crate::memo::MemoId;
use crate::scopes::{Held, Place, Recipe, Scope, ScopeId};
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
    fn shows_a_hand_where_it_answers(&mut self, _touch: bool) {}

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
    lowered: usize,
    entities: Vec<u64>,
    open: Vec<Open>,
    tooltip: bool,
    row_stands: bool,
}

/// A scope being lowered: what was lowered in it so far.
#[derive(Default)]
struct Open {
    id: ScopeId,
    inside: Vec<ScopeId>,
    held: Held,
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
        Self {
            window,
            app,
            authored_path: Vec::new(),
            row: None,
            is_a_row: false,
            lowered: 0,
            entities: Vec::new(),
            open: vec![Open::default()],
            tooltip: false,
            row_stands: false,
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
            lowered: 0,
            entities: Vec::new(),
            open: vec![Open::default()],
            tooltip: true,
            row_stands: false,
        }
    }

    /// To lower the scope at `place`, drawn inside `entities`, and nothing around it.
    pub(crate) fn alone(
        window: &'a mut Window,
        app: &'a mut App,
        place: &Place,
        entities: Vec<u64>,
    ) -> Self {
        slots::begin_lowering(&app.inner.slots, None);
        for segment in &place.path {
            slots::enter_scope(&app.inner.slots, segment.clone());
        }
        Self {
            window,
            app,
            authored_path: place.path.clone(),
            row: place.row,
            is_a_row: false,
            lowered: 0,
            entities,
            open: Vec::new(),
            tooltip: false,
            row_stands: false,
        }
    }

    pub(crate) fn lowered(&self) -> usize {
        self.lowered
    }

    /// What the content of a tooltip, or an element with no view around it, holds.
    pub(crate) fn held(self) -> Held {
        self.open.into_iter().next().unwrap_or_default().held
    }

    fn innermost(&mut self) -> &mut Open {
        self.open.last_mut().expect("a scope being lowered")
    }

    pub(crate) fn entity(
        &mut self,
        entity: u64,
        lower: impl FnOnce(&mut Self) -> wire::Node,
    ) -> wire::Node {
        self.entities.push(entity);
        let node = lower(self);
        self.entities.pop();
        node
    }

    /// What `node`, a child entity's own, does on Back is the view's to do: a host asks its root.
    fn take_child_back(&self, node: &mut wire::Node) -> Option<(usize, u32)> {
        let is_a_child = self.entities.len() > 1;
        let interactivity = node.interactivity_mut().filter(|_| is_a_child)?;
        let back = interactivity.on_back.take()?;
        Some((self.entities.len(), back))
    }

    pub(crate) fn memo(&mut self, memo: crate::memo::Memo) -> wire::Node {
        let crate::memo::Memo { id, recipe, drawn } = memo;
        if self.tooltip | self.row_stands {
            let element = (recipe.build)(self.window, self.app);
            let mut node = self.lower_element(element);
            if let MemoId::Entity(_) = id {
                let back = self.take_child_back(&mut node);
                self.innermost().held.offers_back(back);
            }
            return node;
        }
        let place = Place {
            path: self.authored_path.clone(),
            row: self.row,
            id,
        };
        let inner = self.app.inner.clone();
        let (last, anew) = {
            let mut scopes = inner.scopes.borrow_mut();
            let last = scopes.at(&place);
            debug_assert!(
                !last.is_some_and(|last| self.innermost().inside.contains(&last)),
                "two memos at {place:?}: give each its own id"
            );
            let anew = scopes.why_anew(last, &recipe);
            anew.iter().for_each(|why| scopes.lowers(&place.id, *why));
            (last, anew)
        };
        match last.filter(|_| anew.is_none()) {
            Some(last) => {
                self.row.take();
                let around = self.innermost();
                around.inside.push(last);
                let around = around.id;
                inner.scopes.borrow_mut().goes_on_in(last, around, recipe)
            }
            None => {
                let recipe = Rc::new(recipe);
                let node = self.scope(Rc::new(place), Some(recipe.clone()), |window, app| {
                    (recipe.build)(window, app)
                });
                drop(drawn);
                node
            }
        }
    }

    /// Whether what stands where `memo` is drawn here outlasts its deps.
    pub(crate) fn outlasts(&self, memo: &crate::memo::Memo) -> bool {
        if self.tooltip | self.row_stands {
            return false;
        }
        let place = Place {
            path: self.authored_path.clone(),
            row: self.row,
            id: memo.id.clone(),
        };
        let scopes = self.app.inner.scopes.borrow();
        let last = scopes.at(&place);
        last.is_some_and(|last| scopes.outlasts(last, &memo.recipe))
    }

    /// Lowers the scope at `place`, which `build` draws, into another that takes its place.
    pub(crate) fn scope(
        &mut self,
        place: Rc<Place>,
        recipe: Option<Rc<Recipe>>,
        build: impl FnOnce(&mut Window, &mut App) -> AnyElement,
    ) -> wire::Node {
        let inner = self.app.inner.clone();
        let since = {
            let scopes = inner.scopes.borrow();
            scopes.at(&place).map(|last| scopes.get(last).render)
        };
        let id = slots::begin_journal(&inner.slots);
        inner.measured.open();
        self.open.push(Open {
            id,
            ..Open::default()
        });
        let since_around = inner.kept_from.replace(since);
        let element = build(self.window, self.app);
        let mut node = self.lower_element(element);
        inner.kept_from.set(since_around);
        let back = match place.id {
            MemoId::Entity(_) => self.take_child_back(&mut node),
            MemoId::Named(_) => None,
        };
        let Open {
            inside, mut held, ..
        } = self.open.pop().expect("its own");
        held.offers_back(back);
        assert!(
            recipe.is_none() || node.identity().is_some() || place.row.is_some(),
            "memo {} lowers to a node with no id: give the element it builds one",
            place.id
        );
        let around = self.open.last_mut().map(|around| {
            around.inside.push(id);
            around.id
        });
        let by_deps = recipe.as_ref().map_or(&[][..], |recipe| &recipe.by_deps);
        let mut reads = inner.measured.close();
        reads.retain(|read| !matches!(read, Read::State { id, .. } if by_deps.contains(id)));
        let scope = Scope {
            place,
            entities: self.entities.clone(),
            around,
            inside,
            shell: crate::memo::shell(&mut node),
            journal: slots::end_journal(&inner.slots),
            reads,
            held,
            render: self.app.renders(),
            recipe,
        };
        inner.scopes.borrow_mut().stands(id, scope);
        node
    }

    pub(crate) fn slots(&self) -> &slots::Context {
        &self.app.inner.slots
    }

    pub(crate) fn app_state(&self) -> &crate::context::AppState {
        &self.app.inner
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
        (self.open.len() == 1) & !self.tooltip & !self.row_stands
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
        let held_around = std::mem::take(&mut self.innermost().held);
        let since_around = inner.kept_from.replace(since);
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
        let reads = inner.measured.close().into_iter();
        let (fitted, watched) = reads
            .filter(|read| !read.is_the_state_of(drawer))
            .partition(Read::follows_the_size);
        inner.kept_from.set(since_around);
        let stood = Stood {
            journal: slots::end_journal(&inner.slots),
            held: std::mem::replace(&mut self.innermost().held, held_around),
            watched,
            fitted,
            render: self.app.renders(),
        };
        (node, stood)
    }

    /// A row that stands is in this frame too, lowered in it or not: the view is drawn from what it
    /// was, and again once that moves.
    pub(crate) fn row_stands_with(&mut self, stood: &Stood) {
        let inner = self.app.inner.clone();
        inner.measured.again(&stood.watched);
        let Open { id, held, .. } = self.innermost();
        let Held {
            dense,
            lists,
            uniform_lists,
            back,
            commands: _,
        } = &stood.held;
        lists.iter().for_each(|list| list.goes_on_in(*id));
        for path in uniform_lists {
            inner.uniform_lists.goes_on_in(path, *id);
        }
        held.dense.extend_from_slice(dense);
        held.lists.extend_from_slice(lists);
        held.uniform_lists.extend_from_slice(uniform_lists);
        held.offers_back(*back);
    }

    pub(crate) fn carries_commands(&mut self) {
        self.innermost().held.commands = true;
    }

    /// The host is told of `state` at this place, drawn by the scope being lowered.
    pub(crate) fn draws_list(&mut self, state: &crate::ListState) -> Vec<wire::ListCommand> {
        let by = self.innermost().id;
        self.innermost().held.lists.push(state.clone());
        self.app.inner.lists.draws(state, &self.authored_path, by)
    }

    pub(crate) fn draws_uniform_list(&mut self) -> ScopeId {
        let path = self.authored_path.clone();
        let Open { id, held, .. } = self.innermost();
        held.uniform_lists.push(path);
        *id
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

    pub(crate) fn mark_dense(&mut self) {
        let path = self.authored_path.clone();
        self.innermost().held.dense.push(path);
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

    fn lower(mut self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        self.shows_a_hand_where_it_answers(lowering.touch());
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

    fn shows_a_hand_where_it_answers(&mut self, touch: bool) {
        self.interactivity.shows_a_hand_where_it_answers(touch);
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
                    None if !quiet => app.draws_whole(),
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
            "Backspace, Delete and the undo chords are the engine's: the host refuses a claim on them"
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
