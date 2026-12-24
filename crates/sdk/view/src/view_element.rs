use crate::element::{AnyElement, Element, IntoElement, Lowering, RenderOnce};
use crate::wire;

type ViewRenderer = Box<dyn FnOnce(&mut crate::Window, &mut crate::App) -> AnyElement>;

/// Any entity that renders, type-erased, as native GPUI's `AnyView`: a
/// child entity in its parent's tree, or a tooltip's content. In a tree it
/// is kept as it was last lowered until it, an entity drawn inside it or one
/// its render read notifies; its root has an id. A debug build lowers each
/// reuse again and fails where the two differ.
pub struct AnyView {
    render: ViewRenderer,
    entity: u64,
    of: &'static str,
}

impl<V: crate::Render> From<crate::Entity<V>> for AnyView {
    fn from(entity: crate::Entity<V>) -> Self {
        let id = entity.id;
        Self {
            render: Box::new(move |window, app| {
                entity.update_in_window(app, window, |view, window, cx| {
                    view.render(window, cx).into_any_element()
                })
            }),
            entity: id,
            of: std::any::type_name::<V>(),
        }
    }
}

impl<V: crate::Render> IntoElement for crate::Entity<V> {
    type Element = ViewElement<AnyView>;

    fn into_element(self) -> Self::Element {
        AnyView::from(self).into_element()
    }
}

impl RenderOnce for AnyView {
    fn render(self, _: &mut crate::Window, cx: &mut crate::App) -> impl IntoElement {
        let Self { render, entity, of } = self;
        let version = cx.inner.memos.borrow().version(entity);
        cx.inner.measured.draws(entity, of, version);
        let kept = crate::memo::Memo {
            id: crate::memo::MemoId::Entity(entity),
            deps: Box::new(version),
            same: crate::memo::same::<u64>,
            by_deps: Vec::new(),
            build: render,
        };
        Entered {
            entity,
            inner: kept.into_any_element(),
        }
    }
}

struct Entered {
    entity: u64,
    inner: AnyElement,
}

impl Element for Entered {
    fn defers(&self) -> bool {
        true
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        let Self { entity, inner } = *self;
        lowering.entity(entity, |lowering| lowering.lower_element(inner))
    }
}

impl IntoElement for Entered {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl IntoElement for AnyView {
    type Element = ViewElement<Self>;

    fn into_element(self) -> Self::Element {
        ViewElement::new(self)
    }
}

/// The view counterpart of GPUI's `ViewElement`: it defers a `RenderOnce`
/// component until the lowering pass reaches this element.
#[doc(hidden)]
pub struct ViewElement<V: RenderOnce> {
    view: V,
}

impl<V: RenderOnce> ViewElement<V> {
    #[track_caller]
    pub fn new(view: V) -> Self {
        Self { view }
    }
}

impl<V: RenderOnce> Element for ViewElement<V> {
    fn defers(&self) -> bool {
        true
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        lowering.render_once(self.view)
    }
}

impl<V: RenderOnce> IntoElement for ViewElement<V> {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl<V: RenderOnce> gpui::prelude::FluentBuilder for ViewElement<V> {}
