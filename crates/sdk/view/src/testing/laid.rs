//! A drawn tree laid out by the engine gpui lays views out with, so a test asks where a box stands
//! in a pane of some width, or of some width and height. Every letter is as wide as the next, a
//! Korean syllable as two, and a line is as tall as a letter is wide.
use std::collections::HashMap;

use gpui::{AbsoluteLength, DefiniteLength, EdgesRefinement, Length, StyleRefinement};
use taffy::{
    AlignContent, AlignItems, AvailableSpace, Dimension, LengthPercentage, LengthPercentageAuto,
    NodeId, Rect, Size, Style, TaffyTree,
};

use crate::wire::{Node, Styles};

pub const LETTER: f32 = 6.;

/// Where a box stands, from the top left corner of its pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Place {
    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }
}

/// One text, the box it is cut to, the room it takes, which may reach past that box, and how wide it
/// is on one line.
#[derive(Debug)]
pub struct Said {
    pub says: String,
    pub within: Place,
    pub drawn: Place,
    pub whole: f32,
}

struct Words {
    whole: f32,
    wraps: bool,
}

pub struct Laid {
    boxes: TaffyTree<Words>,
    named: HashMap<String, NodeId>,
    said: Vec<(NodeId, String)>,
    pictures: Vec<NodeId>,
}

pub fn laid(node: &Node, styles: &Styles, width: f32) -> Laid {
    laid_out(node, styles, Dimension::length(width), Dimension::auto())
}

pub fn laid_within(node: &Node, styles: &Styles, (width, height): (f32, f32)) -> Laid {
    let (width, height) = (Dimension::length(width), Dimension::length(height));
    laid_out(node, styles, width, height)
}

fn laid_out(node: &Node, styles: &Styles, width: Dimension, height: Dimension) -> Laid {
    let mut laid = Laid {
        boxes: TaffyTree::new(),
        named: HashMap::new(),
        said: Vec::new(),
        pictures: Vec::new(),
    };
    let drawn = laid.put(node, styles, true);
    let pane = Style {
        size: Size { width, height },
        ..Default::default()
    };
    let pane = laid.boxes.new_with_children(pane, &[drawn]).unwrap();
    let unbounded = Size {
        width: AvailableSpace::MaxContent,
        height: AvailableSpace::MaxContent,
    };
    laid.boxes
        .compute_layout_with_measure(pane, unbounded, |asked, _, words, style| {
            taffy::compute_leaf_layout(
                asked,
                style,
                |_, _| 0.,
                |known, room| words.map_or(Size::ZERO, |words| words.take(known, room.width)),
            )
        })
        .unwrap();
    laid
}

impl Laid {
    pub fn place(&self, key: &str) -> Option<Place> {
        self.named.get(key).map(|node| self.place_of(*node))
    }

    pub fn said(&self) -> Vec<Said> {
        let said = |(text, says): &(NodeId, String)| Said {
            says: says.clone(),
            within: self.place_of(self.boxes.parent(*text).expect("a text stands in a box")),
            drawn: self.place_of(*text),
            whole: whole(says),
        };
        self.said.iter().map(said).collect()
    }

    pub fn pictures(&self) -> Vec<Place> {
        let pictures = self.pictures.iter();
        pictures.map(|picture| self.place_of(*picture)).collect()
    }

    /// An overlay as the host lays it out: its base in the flow of a box as tall as its parent, and what
    /// is over that out of it.
    fn put_overlay(&mut self, node: &Node, styles: &Styles, wraps: bool) -> NodeId {
        let mut holds: Vec<NodeId> = (node.children().iter())
            .map(|child| self.put(child, styles, wraps))
            .collect();
        let over = holds.split_off(holds.len().min(1));
        if !over.is_empty() {
            let edge = LengthPercentageAuto::length(0.);
            let layer = Style {
                display: taffy::Display::Flex,
                position: taffy::Position::Absolute,
                inset: Rect {
                    left: edge,
                    right: edge,
                    top: edge,
                    bottom: edge,
                },
                ..node
                    .style()
                    .map(|id| boxed(&styles[id]))
                    .unwrap_or_default()
            };
            holds.push(self.boxes.new_with_children(layer, &over).unwrap());
        }
        let whole = Dimension::percent(1.);
        let overlay = Style {
            display: taffy::Display::Block,
            size: Size {
                width: whole,
                height: whole,
            },
            ..Default::default()
        };
        self.boxes.new_with_children(overlay, &holds).unwrap()
    }

    fn put(&mut self, node: &Node, styles: &Styles, wraps: bool) -> NodeId {
        let said = node.style().map(|id| &styles[id]);
        let wraps = match said.and_then(|style| style.text.white_space) {
            Some(space) => space == gpui::WhiteSpace::Normal,
            None => wraps,
        };
        let style = said.map(boxed).unwrap_or_default();
        let placed = match node.text() {
            Some(says) => {
                let whole = whole(says);
                let words = Words { whole, wraps };
                let text = self.boxes.new_leaf_with_context(style, words).unwrap();
                self.said.push((text, says.to_owned()));
                text
            }
            None if matches!(node, Node::Overlay { .. }) => self.put_overlay(node, styles, wraps),
            None => {
                let within: &[Node] = match node {
                    Node::Image { .. } => &[],
                    _ => node.children(),
                };
                let within: Vec<NodeId> = (within.iter())
                    .map(|child| self.put(child, styles, wraps))
                    .collect();
                self.boxes.new_with_children(style, &within).unwrap()
            }
        };
        if matches!(node, Node::Image { .. }) {
            self.pictures.push(placed);
        }
        if let Some(key) = node.key() {
            self.named.insert(key.to_owned(), placed);
        }
        placed
    }

    fn place_of(&self, node: NodeId) -> Place {
        let laid = self.boxes.layout(node).unwrap();
        let (left, top) = self.boxes.parent(node).map_or((0., 0.), |around| {
            let around = self.place_of(around);
            (around.left, around.top)
        });
        let (left, top) = (left + laid.location.x, top + laid.location.y);
        Place {
            left,
            top,
            right: left + laid.size.width,
            bottom: top + laid.size.height,
        }
    }
}

impl Words {
    fn take(&self, known: Size<Option<f32>>, room: AvailableSpace) -> Size<f32> {
        let line = known.width.or(match room {
            AvailableSpace::Definite(room) => Some(room),
            AvailableSpace::MinContent | AvailableSpace::MaxContent => None,
        });
        let line = line.filter(|line| self.wraps & (*line >= LETTER));
        let lines = line.map_or(1., |line| (self.whole / line).ceil().max(1.));
        let width = line.map_or(self.whole, |line| self.whole.min(line));
        Size {
            width: known.width.unwrap_or(width),
            height: known.height.unwrap_or(lines * LETTER),
        }
    }
}

fn whole(says: &str) -> f32 {
    let letters = |letter| match letter {
        '가'..='힣' => 2.,
        _ => 1.,
    };
    says.chars().map(letters).sum::<f32>() * LETTER
}

fn px(length: AbsoluteLength) -> f32 {
    f32::from(length.to_pixels(gpui::px(::design::ROOT as f32)))
}

fn part(length: DefiniteLength) -> LengthPercentage {
    match length {
        DefiniteLength::Absolute(length) => LengthPercentage::length(px(length)),
        DefiniteLength::Fraction(part) => LengthPercentage::percent(part),
    }
}

fn part_or_auto(length: Length) -> LengthPercentageAuto {
    match length {
        Length::Definite(length) => part(length).into(),
        Length::Auto => LengthPercentageAuto::auto(),
    }
}

fn dimension(length: Option<Length>) -> Dimension {
    match length {
        Some(Length::Definite(DefiniteLength::Absolute(length))) => Dimension::length(px(length)),
        Some(Length::Definite(DefiniteLength::Fraction(part))) => Dimension::percent(part),
        Some(Length::Auto) | None => Dimension::auto(),
    }
}

fn bound(length: Option<Length>) -> LengthPercentageAuto {
    length.map_or(LengthPercentageAuto::auto(), part_or_auto)
}

fn edges<L, T>(edges: &EdgesRefinement<L>, of: impl Fn(L) -> T, unset: T) -> Rect<T>
where
    L: Clone + std::fmt::Debug + Default + PartialEq,
    T: Copy,
{
    let edge = |length: &Option<L>| length.clone().map_or(unset, &of);
    Rect {
        left: edge(&edges.left),
        right: edge(&edges.right),
        top: edge(&edges.top),
        bottom: edge(&edges.bottom),
    }
}

fn items(align: gpui::AlignItems) -> AlignItems {
    match align {
        gpui::AlignItems::Start => AlignItems::START,
        gpui::AlignItems::End => AlignItems::END,
        gpui::AlignItems::FlexStart => AlignItems::FLEX_START,
        gpui::AlignItems::FlexEnd => AlignItems::FLEX_END,
        gpui::AlignItems::Center => AlignItems::CENTER,
        gpui::AlignItems::Baseline => AlignItems::BASELINE,
        gpui::AlignItems::Stretch => AlignItems::STRETCH,
    }
}

fn content(align: gpui::AlignContent) -> AlignContent {
    match align {
        gpui::AlignContent::Start => AlignContent::START,
        gpui::AlignContent::End => AlignContent::END,
        gpui::AlignContent::FlexStart => AlignContent::FLEX_START,
        gpui::AlignContent::FlexEnd => AlignContent::FLEX_END,
        gpui::AlignContent::Center => AlignContent::CENTER,
        gpui::AlignContent::Stretch => AlignContent::STRETCH,
        gpui::AlignContent::SpaceBetween => AlignContent::SPACE_BETWEEN,
        gpui::AlignContent::SpaceEvenly => AlignContent::SPACE_EVENLY,
        gpui::AlignContent::SpaceAround => AlignContent::SPACE_AROUND,
    }
}

fn boxed(style: &StyleRefinement) -> Style {
    let overflow = |along: Option<gpui::Overflow>| match along {
        Some(gpui::Overflow::Hidden) => taffy::Overflow::Hidden,
        Some(gpui::Overflow::Scroll) => taffy::Overflow::Scroll,
        Some(gpui::Overflow::Clip) => taffy::Overflow::Clip,
        Some(gpui::Overflow::Visible) | None => taffy::Overflow::Visible,
    };
    let gap = |length: Option<DefiniteLength>| length.map_or(LengthPercentage::length(0.), part);
    Style {
        display: match style.display {
            Some(gpui::Display::Flex) => taffy::Display::Flex,
            Some(gpui::Display::None) => taffy::Display::None,
            _ => taffy::Display::Block,
        },
        overflow: taffy::Point {
            x: overflow(style.overflow.x),
            y: overflow(style.overflow.y),
        },
        position: match style.position {
            Some(gpui::Position::Absolute) => taffy::Position::Absolute,
            _ => taffy::Position::Relative,
        },
        inset: edges(&style.inset, part_or_auto, LengthPercentageAuto::auto()),
        size: Size {
            width: dimension(style.size.width),
            height: dimension(style.size.height),
        },
        min_size: Size {
            width: bound(style.min_size.width),
            height: bound(style.min_size.height),
        },
        max_size: Size {
            width: bound(style.max_size.width),
            height: bound(style.max_size.height),
        },
        aspect_ratio: style.aspect_ratio,
        margin: edges(
            &style.margin,
            part_or_auto,
            LengthPercentageAuto::length(0.),
        ),
        padding: edges(&style.padding, part, LengthPercentage::length(0.)),
        border: edges(
            &style.border_widths,
            |width| LengthPercentage::length(px(width)),
            LengthPercentage::length(0.),
        ),
        align_items: style.align_items.map(items).unwrap_or_default(),
        align_self: style.align_self.map(items),
        align_content: style.align_content.map(content).unwrap_or_default(),
        justify_content: style.justify_content.map(content).unwrap_or_default(),
        gap: Size {
            width: gap(style.gap.width),
            height: gap(style.gap.height),
        },
        flex_direction: match style.flex_direction.unwrap_or_default() {
            gpui::FlexDirection::Row => taffy::FlexDirection::Row,
            gpui::FlexDirection::Column => taffy::FlexDirection::Column,
            gpui::FlexDirection::RowReverse => taffy::FlexDirection::RowReverse,
            gpui::FlexDirection::ColumnReverse => taffy::FlexDirection::ColumnReverse,
        },
        flex_wrap: match style.flex_wrap.unwrap_or_default() {
            gpui::FlexWrap::NoWrap => taffy::FlexWrap::NoWrap,
            gpui::FlexWrap::Wrap => taffy::FlexWrap::Wrap,
            gpui::FlexWrap::WrapReverse => taffy::FlexWrap::WrapReverse,
        },
        flex_basis: dimension(style.flex_basis),
        flex_grow: style.flex_grow.unwrap_or(0.),
        flex_shrink: style.flex_shrink.unwrap_or(1.),
        ..Default::default()
    }
}
