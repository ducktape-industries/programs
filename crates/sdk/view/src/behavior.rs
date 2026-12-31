//! Wire-backed behavior elements that have no native GPUI element equivalent.
use crate::Element;

use crate::element::wire_id;
use crate::interactivity::EventListener;
use crate::measured::Part;
use crate::{
    AnyElement, App, ElementId, InteractiveElement, Interactivity, IntoElement, Lowering,
    ParentElement, StatefulInteractiveElement, Window, div, wire,
};
use gpui::{Bounds, CursorStyle, Hsla, Pixels, Size, StyleRefinement, Styled};
use std::any::Any;
use std::rc::Rc;

/// Tells a view where layout put `child`: gpui hands an element its bounds
/// in its prepaint and paint closures, which cannot cross to a view, so
/// the host tells them as an event.
pub struct Sensor {
    id: ElementId,
    child: AnyElement,
    on_bounds: Option<EventListener<Bounds<Pixels>>>,
    style: Box<StyleRefinement>,
}

pub fn sensor(id: impl Into<ElementId>, child: impl IntoElement) -> Sensor {
    Sensor {
        id: id.into(),
        child: child.into_any_element(),
        on_bounds: None,
        style: Box::default(),
    }
}

impl Sensor {
    /// Hears the child's bounds, in the view's pixels (the pixels a
    /// mouse event's `position` is in, so `event.position - bounds.origin`
    /// is the pointer inside the child): when the child comes into view,
    /// and whenever its origin or its size differs from the last heard
    /// while it is in view. Until the first, layout has not run: the view
    /// has no bounds to draw from.
    pub fn on_bounds(
        mut self,
        listener: impl Fn(&Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_bounds = Some(Box::new(listener));
        self
    }
}

impl IntoElement for Sensor {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Sensor {
    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        wire::Node::Sensor {
            id: wire_id(self.id),
            on_bounds: self
                .on_bounds
                .map(|listener| lowering.route(crate::slots::Kind::Bounds, listener)),
            child: Box::new(lowering.lower(self.child)),
            style: lowering.style(&self.style),
        }
    }
}

impl Styled for Sensor {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// `child`, and `held` for as long as a frame the view stands by draws it: a redraw takes the new
/// one before it lets the old one go, a memo the view keeps goes on holding its own, and the last is
/// let go as the child leaves.
pub struct WhileDrawn {
    child: AnyElement,
    held: Rc<dyn Any>,
}

pub fn while_drawn(held: Rc<dyn Any>, child: impl IntoElement) -> WhileDrawn {
    WhileDrawn {
        child: child.into_any_element(),
        held,
    }
}

impl IntoElement for WhileDrawn {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for WhileDrawn {
    fn defers(&self) -> bool {
        true
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        lowering.hold(self.held);
        lowering.lower(self.child)
    }
}

pub struct ResizeHandle {
    interactivity: Box<Interactivity>,
    child: AnyElement,
    grip: Box<Grip>,
    cursor: Option<CursorStyle>,
}

type HoldAt = Box<dyn Fn(Size<Pixels>) -> Option<wire::ResizeHold>>;

/// What a resize handle hears (each move while it is held, and its letting
/// go) and the pane beside it the host holds while it is dragged.
#[derive(Default)]
struct Grip {
    drag: Option<EventListener<(Pixels, Pixels)>>,
    release: Option<EventListener<()>>,
    hold: Option<HoldAt>,
}

/// What a pointer takes along. The app lays what it is taken by over all of `child` and hears the left
/// button alone there, so no other press reaches the handle, what it holds or what lies under it. What
/// opens a menu by the right button lies over the handle, beside it.
pub fn resize_handle(id: impl Into<ElementId>, child: impl IntoElement) -> ResizeHandle {
    let mut interactivity = Box::<Interactivity>::default();
    interactivity.id = Some(id.into());
    ResizeHandle {
        interactivity,
        child: child.into_any_element(),
        grip: Box::default(),
        cursor: Some(CursorStyle::ResizeLeftRight),
    }
}

impl ResizeHandle {
    pub fn on_drag(
        mut self,
        listener: impl Fn(&(Pixels, Pixels), &mut Window, &mut App) + 'static,
    ) -> Self {
        self.grip.drag = Some(Box::new(listener));
        self
    }

    pub fn on_release(mut self, listener: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        self.grip.release = Some(Box::new(listener));
        self
    }

    pub fn cursor(mut self, cursor: CursorStyle) -> Self {
        self.cursor = Some(cursor);
        self
    }

    pub fn holds(
        mut self,
        at: impl Fn(Size<Pixels>) -> Option<wire::ResizeHold> + 'static,
    ) -> Self {
        self.grip.hold = Some(Box::new(at));
        self
    }
}

impl IntoElement for ResizeHandle {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl InteractiveElement for ResizeHandle {
    fn interactivity(&mut self) -> &mut Interactivity {
        &mut self.interactivity
    }
}
impl StatefulInteractiveElement for ResizeHandle {}

impl Styled for ResizeHandle {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.interactivity.base_style
    }
}

impl Element for ResizeHandle {
    fn id(&self) -> Option<ElementId> {
        self.interactivity.id.clone()
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        let style = lowering.style(&self.interactivity.base_style);
        let interactivity = self.interactivity.into_wire(lowering);
        let grip = *self.grip;
        let hold = grip.hold.and_then(|at| {
            let hold = at(lowering.viewport());
            lowering.follow(
                Part::Hold(hold),
                Box::new(move |size, _| Part::Hold(at(size))),
            );
            hold
        });
        wire::Node::ResizeHandle {
            id: lowering.own_id(),
            on_press: None,
            on_release: grip
                .release
                .map(|listener| lowering.route(crate::slots::Kind::Release, listener)),
            on_drag: grip
                .drag
                .map(|listener| lowering.route(crate::slots::Kind::Drag, listener)),
            cursor: self.cursor.map(wire_cursor),
            content: Box::new(lowering.lower(self.child)),
            style,
            interactivity,
            hold,
        }
    }
}

pub struct ModalOverlay {
    id: ElementId,
    base: AnyElement,
    fit_base: bool,
    modal: Option<AnyElement>,
    label: Box<str>,
    style: Box<StyleRefinement>,
    backdrop: Hsla,
    on_dismiss: Option<EventListener<()>>,
}

/// `modal` over `base`, named `label`: what the dialog is, as assistive
/// technology announces it. An open modal has a name: an empty `label`
/// panics, where the host would draw the modal as no dialog at all.
///
/// `base` sits under `id` whether or not a modal is open: in one [`wire::Node::Overlay`] with it, or,
/// where it is fitted ([`ModalOverlay::fit_base`]), in one box, over which the modal comes in an
/// overlay named `<id>-modal`. The host
/// keeps a list's scroll and a field's state by the ids above it, so a modal opening must not move
/// the base to a new path; and a node that changes its kind is sent again with all it holds, so a
/// modal coming and going costs what the modal holds and never what the base does. With no modal
/// the overlay fills what it stands in and hears nothing: its name, its style, its backdrop and its
/// dismiss are the modal's.
pub fn modal_overlay(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    base: impl IntoElement,
    modal: Option<impl IntoElement>,
) -> ModalOverlay {
    let label = label.into();
    assert!(
        modal.is_none() || !label.is_empty(),
        "an open modal_overlay is a dialog, and a dialog has a name: its label is empty"
    );
    ModalOverlay {
        id: id.into(),
        base: base.into_any_element(),
        fit_base: false,
        modal: modal.map(IntoElement::into_any_element),
        label: label.into_boxed_str(),
        style: Box::default(),
        backdrop: Hsla::transparent_black(),
        on_dismiss: None,
    }
}

impl ModalOverlay {
    /// `base` is as tall as what it holds, up to the most its parent has room for, whether or not a
    /// modal is open.
    pub fn fit_base(mut self, fit: bool) -> Self {
        self.fit_base = fit;
        self
    }

    /// The base in a box no modal changes, and out of its flow the modal in an overlay of its own, with
    /// nothing under it there. The host lays an overlay out at its parent's height, and a parent that is
    /// as tall as what it holds has none: a base in that overlay would take all the height it could.
    fn over_a_fitted_base(self) -> crate::Stateful<crate::Div> {
        let Self {
            id,
            base,
            modal,
            label,
            style,
            backdrop,
            on_dismiss,
            ..
        } = self;
        let over = modal.map(|modal| {
            let over = ModalOverlay {
                id: ElementId::Name(format!("{id}-modal").into()),
                base: div().into_any_element(),
                fit_base: false,
                modal: Some(modal),
                label,
                style,
                backdrop,
                on_dismiss,
            };
            div().absolute().inset_0().child(over)
        });
        div()
            .id(id)
            .relative()
            .w_full()
            .flex_initial()
            .min_h_0()
            .flex()
            .flex_col()
            .child(base)
            .children(over)
    }

    pub fn backdrop(mut self, color: impl Into<Hsla>) -> Self {
        self.backdrop = color.into();
        self
    }
    pub fn on_dismiss(mut self, listener: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Box::new(listener));
        self
    }
}

impl IntoElement for ModalOverlay {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for ModalOverlay {
    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        if self.fit_base {
            return Element::lower(Box::new(self.over_a_fitted_base()), lowering);
        }
        let is_open = self.modal.is_some();
        let style = match is_open {
            true => self.style.bg(self.backdrop),
            false => StyleRefinement::default().size_full(),
        };
        let label = is_open.then_some(self.label);
        let on_dismiss = self.on_dismiss.filter(|_| is_open);
        let children = std::iter::once(self.base).chain(self.modal);
        wire::Node::Overlay {
            id: wire_id(self.id),
            label: label.map(String::from),
            style: lowering.style(&style),
            on_dismiss: on_dismiss
                .map(|listener| lowering.route(crate::slots::Kind::Dismiss, listener)),
            children: children.map(|child| lowering.lower(child)).collect(),
        }
    }
}

impl Styled for ModalOverlay {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// A panel the host draws over a scrim, holding the view's content: a
/// bottom sheet under a Compact body, a centred modal elsewhere
/// ([`wire::Node::Sheet`]). The view owns what is inside and whether it is
/// open (it renders the sheet or not); the host owns the drag, the scrim,
/// the snap and the keyboard lift. `label` names the dialog, as
/// [`modal_overlay`]'s does. It holds every child given, as a `div` does,
/// in one column when there is more than one, and the host scrolls what the
/// body has no room for. A body that fits itself to the sheet, as a list
/// under a head that stands still does, goes in as its one child.
pub struct Sheet {
    id: ElementId,
    label: String,
    children: Vec<AnyElement>,
    detents: Vec<f32>,
    style: Box<StyleRefinement>,
    on_dismiss: Option<EventListener<()>>,
}

/// A [`Sheet`] named `label`, as tall as what it holds (at most the body)
/// until [`Sheet::detents`] gives it snap points, as the Expo kit's `Sheet`
/// sizes itself without `snaps`. An open sheet is a dialog, and a dialog
/// has a name: an empty `label` panics.
pub fn sheet(id: impl Into<ElementId>, label: impl Into<String>) -> Sheet {
    let label = label.into();
    assert!(
        !label.is_empty(),
        "a sheet is a dialog, and a dialog has a name: its label is empty"
    );
    Sheet {
        id: id.into(),
        label,
        children: Vec::new(),
        detents: Vec::new(),
        style: Box::default(),
        on_dismiss: None,
    }
}

impl Sheet {
    /// Where the sheet rests, as fractions of the body's height above zero,
    /// ascending, one to eight, instead of as tall as what it holds; the
    /// first is where it opens, and a drag below the first dismisses (a
    /// list that can outgrow the screen scrolls inside one snap: Expo's
    /// `snaps={['85%']}`). Anything else panics here, where the author sees
    /// it, instead of the host refusing the whole frame.
    pub fn detents(mut self, detents: impl IntoIterator<Item = f32>) -> Self {
        self.detents = detents.into_iter().collect();
        assert!(
            (1..=8).contains(&self.detents.len())
                && self.detents.iter().all(|d| *d > 0. && *d <= 1.)
                && self.detents.windows(2).all(|pair| pair[0] < pair[1]),
            "sheet detents are one to eight fractions of the body above zero, ascending: the host refuses {:?}",
            self.detents
        );
        self
    }
    /// The scrim was pressed, the panel dragged down, or Escape pressed:
    /// the view closes the sheet (stops rendering it).
    pub fn on_dismiss(mut self, listener: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Box::new(listener));
        self
    }
}

impl ParentElement for Sheet {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl IntoElement for Sheet {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Sheet {
    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        let mut children = self.children;
        let child = match children.len() {
            0 => wire::Node::empty(),
            1 => lowering.lower(children.remove(0)),
            _ => lowering.lower(div().flex().flex_col().children(children)),
        };
        wire::Node::Sheet {
            id: wire_id(self.id),
            label: Some(self.label),
            style: lowering.style(&self.style),
            detents: self.detents,
            on_dismiss: self
                .on_dismiss
                .map(|listener| lowering.route(crate::slots::Kind::Dismiss, listener)),
            child: Box::new(child),
            docks_below: Some(::design::width::COMPACT_BELOW as f32),
        }
    }
}

impl Styled for Sheet {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

fn wire_cursor(cursor: CursorStyle) -> wire::mouse::Cursor {
    use wire::mouse::Cursor;
    match cursor {
        CursorStyle::Arrow => Cursor::Idle,
        CursorStyle::IBeam | CursorStyle::IBeamCursorForVerticalLayout => Cursor::Text,
        CursorStyle::Crosshair => Cursor::Crosshair,
        CursorStyle::ClosedHand => Cursor::Grabbing,
        CursorStyle::OpenHand => Cursor::Grab,
        CursorStyle::PointingHand => Cursor::Pointer,
        CursorStyle::ResizeLeft | CursorStyle::ResizeRight | CursorStyle::ResizeLeftRight => {
            Cursor::ResizingHorizontally
        }
        CursorStyle::ResizeUp | CursorStyle::ResizeDown | CursorStyle::ResizeUpDown => {
            Cursor::ResizingVertically
        }
        CursorStyle::ResizeUpLeftDownRight => Cursor::ResizingDiagonallyUp,
        CursorStyle::ResizeUpRightDownLeft => Cursor::ResizingDiagonallyDown,
        CursorStyle::ResizeColumn => Cursor::ResizingColumn,
        CursorStyle::ResizeRow => Cursor::ResizingRow,
        CursorStyle::OperationNotAllowed => Cursor::NotAllowed,
        CursorStyle::DragLink => Cursor::Alias,
        CursorStyle::DragCopy => Cursor::Copy,
        CursorStyle::ContextualMenu => Cursor::ContextMenu,
    }
}

impl gpui::prelude::FluentBuilder for Sensor {}
impl gpui::prelude::FluentBuilder for ResizeHandle {}
impl gpui::prelude::FluentBuilder for ModalOverlay {}
impl gpui::prelude::FluentBuilder for Sheet {}

#[cfg(test)]
mod tests;
