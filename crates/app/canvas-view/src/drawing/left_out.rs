//! What of a frame Grida would draw and gpui is not asked to, for whoever looks to be told of it.
use std::collections::BTreeSet;

use grida::cg::alignment::Alignment;
use grida::cg::fe::LayerEffects;
use grida::cg::types::{
    BlendMode, CornerSmoothing, ImageFilters, ImagePaint, ImagePaintFit, LayerBlendMode, Paint,
    Paints,
};
use grida::node::scene_graph::SceneGraph;
use grida::node::schema::{Node, NodeId, NodeTrait};

/// Something a frame has and is shown without.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LeftOut {
    Unread,
    Combined,
    Masks,
    Blends,
    Backdrops,
    Glass,
    Noise,
    Smooth,
    Pictures,
    Shadows,
}

impl LeftOut {
    pub fn name(self) -> &'static str {
        match self {
            LeftOut::Unread => say!(left_out_unread),
            LeftOut::Combined => say!(left_out_combined),
            LeftOut::Masks => say!(left_out_masks),
            LeftOut::Blends => say!(left_out_blends),
            LeftOut::Backdrops => say!(left_out_backdrops),
            LeftOut::Glass => say!(left_out_glass),
            LeftOut::Noise => say!(left_out_noise),
            LeftOut::Smooth => say!(left_out_smooth),
            LeftOut::Pictures => say!(left_out_pictures),
            LeftOut::Shadows => say!(left_out_shadows),
        }
    }
}

/// What `node` and all under it is shown without.
pub fn of(graph: &SceneGraph, id: &NodeId, found: &mut BTreeSet<LeftOut>) {
    let Ok(node) = graph.get_node(id) else {
        return;
    };
    if !node.active() {
        return;
    }
    let is_blended = !matches!(
        node.blend_mode(),
        LayerBlendMode::PassThrough | LayerBlendMode::Blend(BlendMode::Normal)
    );
    let paints = node.fills().into_iter().chain(strokes(node));
    for paint in paints
        .flat_map(Paints::iter)
        .filter(|paint| paint.visible())
    {
        if paint.blend_mode() != BlendMode::Normal {
            found.insert(LeftOut::Blends);
        }
        if matches!(paint, Paint::Image(picture) if is_changed(picture)) {
            found.insert(LeftOut::Pictures);
        }
    }
    let none = LayerEffects::new();
    let effects = node.effects().unwrap_or(&none);
    let is_a_box = matches!(
        node,
        Node::Container(_) | Node::Rectangle(_) | Node::Image(_)
    );
    if matches!(node, Node::Image(node) if is_changed(&node.fill)) {
        found.insert(LeftOut::Pictures);
    }
    let has = [
        (LeftOut::Combined, matches!(node, Node::BooleanOperation(_))),
        (LeftOut::Masks, node.mask().is_some()),
        (LeftOut::Blends, is_blended),
        (
            LeftOut::Backdrops,
            effects
                .backdrop_blur
                .as_ref()
                .is_some_and(|blur| blur.active),
        ),
        (
            LeftOut::Glass,
            effects.glass.as_ref().is_some_and(|glass| glass.active),
        ),
        (
            LeftOut::Noise,
            effects.noises.iter().any(|noise| noise.active),
        ),
        (
            LeftOut::Smooth,
            smoothing(node).is_some_and(|smooth| smooth.0 > 0.),
        ),
        (
            LeftOut::Shadows,
            !is_a_box && effects.shadows.iter().any(|shadow| shadow.active()),
        ),
    ];
    found.extend(
        has.into_iter()
            .filter(|(_, has)| *has)
            .map(|(what, _)| what),
    );
    for child in graph.get_children(id).into_iter().flatten() {
        of(graph, child, found);
    }
}

/// Whether a picture is asked to look another way than as it is, fit into its box.
fn is_changed(picture: &ImagePaint) -> bool {
    !matches!(picture.fit, ImagePaintFit::Fit(_))
        || !picture.quarter_turns.is_multiple_of(4)
        || picture.alignement != Alignment::CENTER
        || picture.filters != ImageFilters::default()
}

fn strokes(node: &Node) -> Option<&Paints> {
    Some(match node {
        Node::Tray(node) => &node.strokes,
        Node::Container(node) => &node.strokes,
        Node::Rectangle(node) => &node.strokes,
        Node::Image(node) => &node.strokes,
        Node::Ellipse(node) => &node.strokes,
        Node::Polygon(node) => &node.strokes,
        Node::RegularPolygon(node) => &node.strokes,
        Node::RegularStarPolygon(node) => &node.strokes,
        Node::Line(node) => &node.strokes,
        Node::Path(node) => &node.strokes,
        Node::Vector(node) => &node.strokes,
        _ => return None,
    })
}

fn smoothing(node: &Node) -> Option<CornerSmoothing> {
    Some(match node {
        Node::Tray(node) => node.corner_smoothing,
        Node::Container(node) => node.corner_smoothing,
        Node::Rectangle(node) => node.corner_smoothing,
        Node::Image(node) => node.corner_smoothing,
        _ => return None,
    })
}
