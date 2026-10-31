use crate::{AnyElement, Element, IntoElement, Lowering, ParentElement, wire};
use gpui::{AbsoluteLength, Anchor, AnchoredPositionMode, Edges, Pixels, Point};
use std::fmt::Debug;

/// A native GPUI anchored element lowered as a bounded host primitive.
pub struct Anchored {
    children: Vec<AnyElement>,
    anchor: wire::Anchor,
    fit: Fit,
    position: Option<[f32; 2]>,
    position_mode: wire::AnchoredPositionMode,
    offset: Option<Point<AbsoluteLength>>,
}

enum Fit {
    SwitchAnchor,
    SnapToWindow,
    SnapToWindowWithMargin(Edges<AbsoluteLength>),
}

#[track_caller]
pub fn anchored() -> Anchored {
    Anchored {
        children: Vec::new(),
        anchor: wire::Anchor::TopLeft,
        fit: Fit::SwitchAnchor,
        position: None,
        position_mode: wire::AnchoredPositionMode::Window,
        offset: None,
    }
}

impl Anchored {
    pub fn anchor(mut self, anchor: Anchor) -> Self {
        self.anchor = to_wire_anchor(anchor);
        self
    }

    pub fn position(mut self, position: Point<Pixels>) -> Self {
        self.position = Some([f32::from(position.x), f32::from(position.y)]);
        self
    }

    pub fn offset<T>(mut self, offset: Point<T>) -> Self
    where
        T: Into<AbsoluteLength> + Clone + Debug + Default + PartialEq,
    {
        self.offset = Some(offset.map(Into::into));
        self
    }

    pub fn position_mode(mut self, mode: AnchoredPositionMode) -> Self {
        self.position_mode = to_wire_position_mode(mode);
        self
    }

    pub fn snap_to_window(mut self) -> Self {
        self.fit = Fit::SnapToWindow;
        self
    }

    pub fn snap_to_window_with_margin<T>(mut self, edges: impl Into<Edges<T>>) -> Self
    where
        T: Into<AbsoluteLength> + Clone + Debug + Default + PartialEq,
    {
        self.fit = Fit::SnapToWindowWithMargin(edges.into().map(|edge| edge.clone().into()));
        self
    }
}

impl ParentElement for Anchored {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Element for Anchored {
    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        let this = *self;
        let rem = lowering.rem_size();
        let fit = match this.fit {
            Fit::SwitchAnchor => wire::AnchoredFitMode::SwitchAnchor,
            Fit::SnapToWindow => wire::AnchoredFitMode::SnapToWindow,
            Fit::SnapToWindowWithMargin(margin) => {
                let edges = margin.map(|edge| f32::from(edge.to_pixels(rem)));
                wire::AnchoredFitMode::SnapToWindowWithMargin([
                    edges.top,
                    edges.right,
                    edges.bottom,
                    edges.left,
                ])
            }
        };
        let offset = this
            .offset
            .map(|offset| offset.map(|length| f32::from(length.to_pixels(rem))))
            .map(|offset| [offset.x, offset.y]);
        wire::Node::Anchored {
            anchor: this.anchor,
            fit,
            position: this.position,
            position_mode: this.position_mode,
            offset,
            children: this
                .children
                .into_iter()
                .map(|child| lowering.lower_element(child))
                .collect(),
        }
    }
}

impl IntoElement for Anchored {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

fn to_wire_anchor(value: Anchor) -> wire::Anchor {
    match value {
        Anchor::TopLeft => wire::Anchor::TopLeft,
        Anchor::TopRight => wire::Anchor::TopRight,
        Anchor::BottomLeft => wire::Anchor::BottomLeft,
        Anchor::BottomRight => wire::Anchor::BottomRight,
        Anchor::TopCenter => wire::Anchor::TopCenter,
        Anchor::BottomCenter => wire::Anchor::BottomCenter,
        Anchor::LeftCenter => wire::Anchor::LeftCenter,
        Anchor::RightCenter => wire::Anchor::RightCenter,
    }
}

fn to_wire_position_mode(value: AnchoredPositionMode) -> wire::AnchoredPositionMode {
    match value {
        AnchoredPositionMode::Window => wire::AnchoredPositionMode::Window,
        AnchoredPositionMode::Local => wire::AnchoredPositionMode::Local,
    }
}

impl gpui::prelude::FluentBuilder for Anchored {}
