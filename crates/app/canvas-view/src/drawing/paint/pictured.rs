//! Which nodes of a frame gpui has no paint for, and so are drawn as pictures: a node, or the
//! smallest group that has to be put together before anyone sees it. All else stays a box, a path or
//! text of gpui's, which the graphics card draws anew at no cost.
use std::collections::HashMap;

use grida::cg::types::{BlendMode, ImageFilters};
use grida::node::scene_graph::SceneGraph;

use super::svg::Reach;
use super::*;
use crate::drawing::{Pictures, glyphs};
use canvas_document::layout::Layout;
use canvas_document::letters::Lines;

/// How much is one picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// A node's own box, and not what stands in it.
    Own,
    /// A node and all in it.
    Whole,
    /// A mask and all it is laid over, which stands before it.
    Masked,
}

pub type Pictured = HashMap<NodeId, Part>;

/// Every node of a frame that has to be a picture and can be one.
pub fn pictured(layout: &Layout, pictures: &Pictures) -> Pictured {
    let mut found = Pictured::new();
    find(layout, pictures, layout.frame, &mut found);
    found
}

fn find(layout: &Layout, pictures: &Pictures, id: NodeId, found: &mut Pictured) {
    let graph = &layout.scene.graph;
    let Some(node) = graph.get_node(&id).ok().filter(|node| node.active()) else {
        return;
    };
    let children = graph.get_children(&id).map_or(&[][..], Vec::as_slice);
    let is_box = is_a_box(node);
    let placed = layout.geometry.get_transform(&id).unwrap_or_default();
    let can_be = |part: &Part| can_be_written(graph, pictures, id, *part);
    let is_put_together = (!is_box && is_beyond(node))
        || (line_of(node).is_none() && is_bent(&placed))
        || (!children.is_empty() && is_seen_as_one(node))
        || loses_cut(layout, id);
    let whole = is_put_together.then_some(Part::Whole);
    let own = (is_box && is_beyond(node)).then_some(Part::Own);
    if let Some(part) = whole.filter(can_be).or_else(|| own.filter(can_be)) {
        found.insert(id, part);
    }
    if matches!(node, Node::BooleanOperation(_)) {
        // What stands in it is the shape it has, and is not seen by itself.
        return;
    }
    for child in children {
        find(layout, pictures, *child, found);
    }
    for (from, at) in masked(graph, children) {
        let mut run = children[from..=at].iter();
        if run.all(|child| can_be_written(graph, pictures, *child, Part::Masked)) {
            found.insert(children[at], Part::Masked);
        }
    }
}

/// Each run of `children` a mask is laid over, as where it begins and where its mask stands.
pub fn masked(graph: &SceneGraph, children: &[NodeId]) -> Vec<(usize, usize)> {
    let mut from = 0;
    let masks = children.iter().enumerate().filter_map(|(at, child)| {
        let node = graph.get_node(child).ok()?;
        (node.active() && node.mask().is_some()).then(|| (std::mem::replace(&mut from, at + 1), at))
    });
    masks.collect()
}

/// Whether `part` of a node can be told in an SVG: every letter is in a face carried here, and every
/// photo of a kind the app opens in an SVG, which another SVG is not.
pub fn can_be_written(graph: &SceneGraph, pictures: &Pictures, id: NodeId, part: Part) -> bool {
    let Some(node) = graph.get_node(&id).ok().filter(|node| node.active()) else {
        return true;
    };
    let is_open = |photo: &ImagePaint| {
        let photo = pictures.get(&photo.image);
        photo.is_none_or(|photo| svg::read(&photo).is_some())
    };
    let is_alone = part == Part::Own || matches!(node, Node::BooleanOperation(_));
    let mut children = graph.get_children(&id).into_iter().flatten();
    glyphs::can_be_written(node)
        && photos(node).all(is_open)
        && (is_alone || children.all(|child| can_be_written(graph, pictures, *child, part)))
}

/// Every photo a node is painted with.
pub fn photos(node: &Node) -> impl Iterator<Item = &ImagePaint> {
    let (own, runs) = match node {
        Node::Image(node) => (Some(&node.fill), &[][..]),
        Node::AttributedText(node) => (None, &node.attributed_string.runs[..]),
        _ => (None, &[][..]),
    };
    let runs = runs.iter().flat_map(|run| {
        let strokes = run.strokes.iter().flat_map(Paints::iter);
        run.fills.iter().flatten().chain(strokes)
    });
    let paints = node.fills().into_iter().chain(strokes(node));
    let photos = { paints.flat_map(Paints::iter).chain(runs) }.filter_map(|paint| match paint {
        Paint::Image(photo) if paint.visible() => Some(photo),
        _ => None,
    });
    photos.chain(own)
}

/// What a node is lined with.
pub fn strokes(node: &Node) -> Option<&Paints> {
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
        Node::BooleanOperation(node) => &node.strokes,
        Node::TextSpan(node) => &node.strokes,
        Node::AttributedText(node) => &node.strokes,
        _ => return None,
    })
}

/// Whether the box of `id` cuts off some of what stands in it.
fn cuts_off(layout: &Layout, id: NodeId, node: &Node) -> bool {
    fn sticks_out(layout: &Layout, id: NodeId, at: &AffineTransform, room: Reach) -> bool {
        let graph = &layout.scene.graph;
        let children = graph.get_children(&id).into_iter().flatten();
        { children }.any(|child| {
            let placed = layout.geometry.get_transform(child).unwrap_or_default();
            let placed = at.compose(&placed);
            let is_in = room.holds(Reach::of(layout, *child).placed(&placed));
            let cuts = matches!(graph.get_node(child), Ok(Node::Container(rec)) if rec.clip);
            !is_in || (!cuts && sticks_out(layout, *child, &placed, room))
        })
    }
    matches!(node, Node::Container(rec) if rec.clip)
        && sticks_out(
            layout,
            id,
            &AffineTransform::identity(),
            Reach::of(layout, id),
        )
}

/// Whether what the box of `id` cuts off would show all the same. gpui cuts to a box that stands
/// upright on the screen and to no other.
pub fn loses_cut(layout: &Layout, id: NodeId) -> bool {
    let world = layout.geometry.get_world_transform(&id).unwrap_or_default();
    { layout.scene.graph.get_node(&id) }
        .is_ok_and(|node| is_turned(&world) && cuts_off(layout, id, node))
}

fn is_turned(placed: &AffineTransform) -> bool {
    placed.rotation().abs() > 1e-4
}

pub fn is_opaque(fills: &Paints) -> bool {
    fills.iter().any(
        |paint| matches!(paint, Paint::Solid(solid) if paint.visible() && solid.color.a == 255),
    )
}

/// Whether a node is more than moved and turned where it stands.
fn is_bent(placed: &AffineTransform) -> bool {
    let [[a, c, _], [b, d, _]] = placed.matrix;
    (a - d).abs() > 1e-4 || (b + c).abs() > 1e-4 || (a.hypot(b) - 1.).abs() > 1e-4
}

/// Whether an effect of a node shows what stands in it. The shadow of a box nothing is seen through
/// is the box's own.
fn is_seen_as_one(node: &Node) -> bool {
    let Node::Container(rec) = node else {
        return false;
    };
    let casts = |shadow: &FilterShadowEffect| matches!(shadow, FilterShadowEffect::DropShadow(shadow) if shadow.active);
    rec.effects.blur.as_ref().is_some_and(|blur| blur.active)
        || (!is_opaque(&rec.fills) && rec.effects.shadows.iter().any(casts))
}

fn is_plain(paint: &Paint) -> bool {
    !paint.visible() || matches!(paint, Paint::Solid(_)) && paint.blend_mode() == BlendMode::Normal
}

/// Whether a round corner of one of `cuts` takes some of a node away that is `placed` among them.
/// A text is where its `lines` are: its box may be far wider, and has no height but one the file
/// gives it.
pub fn loses_corner(
    layout: &Layout,
    (id, node): (NodeId, &Node),
    lines: Option<&Lines>,
    placed: &AffineTransform,
    cuts: &[Cut],
) -> bool {
    let is_off = |part: Reach| is_rounded_off(part.placed(placed).area(), cuts);
    match lines {
        Some(lines) => glyphs::stand(lines, node).any(|line| is_off(line.into())),
        None => is_off(Reach::of(layout, id)),
    }
}

/// Whether a round corner of one of `cuts` takes some of `area` away.
pub fn is_rounded_off(area: Rectangle, cuts: &[Cut]) -> bool {
    cuts.iter().any(|cut| {
        let is_beside = area.x > cut.area.x + cut.area.width
            || area.y > cut.area.y + cut.area.height
            || area.x + area.width < cut.area.x
            || area.y + area.height < cut.area.y;
        if is_beside {
            return false;
        }
        let (shown, _) = self::cut(area, [0.; 4], &[*cut]);
        let left = shown.x - cut.area.x;
        let top = shown.y - cut.area.y;
        let right = cut.area.width - left - shown.width;
        let bottom = cut.area.height - top - shown.height;
        let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
        { corners.into_iter().zip(cut.radii) }.any(|([across, down], radius)| {
            let [across, down] = [radius - across, radius - down];
            across > 0. && down > 0. && across.hypot(down) > radius + 0.1
        })
    })
}

/// Whether gpui has no way to paint the node itself.
pub fn is_beyond(node: &Node) -> bool {
    let none = LayerEffects::new();
    let effects = node.effects().unwrap_or(&none);
    let blurs = effects.blur.as_ref().is_some_and(|blur| blur.active);
    let on_a_box = |paint: &Paint, is_round: bool| {
        paint.blend_mode() == BlendMode::Normal
            && match paint {
                Paint::Image(paint) => {
                    matches!(paint.fit, ImagePaintFit::Fit(_))
                        && paint.quarter_turns.is_multiple_of(4)
                        && paint.alignement == grida::cg::alignment::Alignment::CENTER
                        && paint.filters == ImageFilters::default()
                }
                Paint::Solid(_) => true,
                // A picture of it can't be cut to a round box without its edge.
                _ => !blurs && (!is_round || gradient::is_plain(paint)),
            }
    };
    let (fills, strokes): (Vec<&Paint>, Vec<&Paint>) = match node {
        Node::TextSpan(rec) => (rec.fills.iter().collect(), rec.strokes.iter().collect()),
        Node::AttributedText(rec) => {
            let runs = || rec.attributed_string.runs.iter();
            (
                rec.fills
                    .iter()
                    .chain(runs().flat_map(|run| run.fills.iter().flatten()))
                    .collect(),
                rec.strokes
                    .iter()
                    .chain(runs().flat_map(|run| run.strokes.iter().flat_map(Paints::iter)))
                    .collect(),
            )
        }
        _ => {
            let skin = with_skin(node, |skin| {
                let is_round = !skin.radius.is_zero();
                // gpui knows round corners and no other.
                let is_shaped = is_round && shaped(skin.radius, skin.smoothing);
                let fills = { skin.fills.iter() }.filter(|paint| paint.visible());
                let lined = skin.strokes.iter().any(Paint::visible);
                let is_melted = |paint: &Paint| blurs && matches!(paint, Paint::Image(_));
                !{ fills }.all(|paint| on_a_box(paint, is_round) && !is_melted(paint))
                    || !skin.strokes.iter().all(is_plain)
                    || (is_shaped && !solid_stack(skin.fills))
                    || (blurs && lined)
            });
            if let Some(is_beyond) = skin {
                return is_beyond;
            }
            let Some(line) = line_of(node) else {
                return false;
            };
            (
                line.fills.into_iter().flat_map(Paints::iter).collect(),
                line.strokes.iter().collect(),
            )
        }
    };
    let is_text = Lettering::of(node).is_some();
    let many = fills.iter().filter(|paint| paint.visible()).count() > 1;
    let lined = match node {
        Node::TextSpan(rec) => rec.stroke_width > 0. && strokes.iter().any(|paint| paint.visible()),
        Node::AttributedText(rec) => {
            rec.stroke_width > 0. && strokes.iter().any(|paint| paint.visible())
        }
        _ => false,
    };
    let varied = match node {
        Node::TextSpan(rec) => letters::is_varied(&rec.text_style),
        Node::AttributedText(rec) => {
            (rec.attributed_string.runs.iter()).any(|run| letters::is_varied(&run.style))
        }
        _ => false,
    };
    !fills.iter().chain(&strokes).all(|paint| is_plain(paint))
        || (is_text && matches!(node, Node::TextSpan(_)) && many)
        || lined
        || varied
        || blurs
        || effects.shadows.iter().any(FilterShadowEffect::active)
}
