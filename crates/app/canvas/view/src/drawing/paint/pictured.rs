//! Which nodes of a frame gpui has no paint for, and so are drawn as pictures: a node, or the
//! smallest group that has to be put together before anyone sees it. All else stays a box, a path or
//! text of gpui's, which the graphics card draws anew at no cost.
use std::collections::{HashMap, HashSet};

use grida::cg::types::{BlendMode, ImageFilters};
use grida::node::scene_graph::SceneGraph;

use super::svg::{Reach, is_surface, mix, opacity, paint_mix};
use super::under::{Under, needed, sees};
use super::*;
use crate::drawing::Pictures;
use crate::drawing::glyphs::{self, Told};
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

#[derive(Default)]
pub struct Pictured {
    parts: HashMap<NodeId, Part>,
    /// Those that show what is under them where some of that can't be told in a picture.
    untold: HashSet<NodeId>,
    /// A box that shows its surroundings has a picture of them even when the box is small.
    /// Where that picture stands by itself, keep how far it looks for the pan that brings it in.
    through: Vec<(NodeId, Reach)>,
    /// Those that show what the frame lies on, and how much of the canvas each needs.
    pub open: Vec<(NodeId, Reach)>,
}

impl Pictured {
    pub fn get(&self, id: &NodeId) -> Option<&Part> {
        self.parts.get(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&NodeId, &Part)> {
        self.parts.iter()
    }

    /// Those whose surroundings have not even reached the window, allowing for pixel rounding.
    pub fn away(&self, window: Reach) -> impl Iterator<Item = NodeId> + '_ {
        let near = window.out(OFF_AFAR);
        self.through
            .iter()
            .filter_map(move |&(id, area)| area.and(near).is_none().then_some(id))
    }

    pub fn is_untold(&self, id: NodeId) -> bool {
        self.untold.contains(&id)
    }
}

/// Every node of a frame that has to be a picture and can be one.
pub fn pictured(layout: &Layout, pictures: &Pictures) -> Pictured {
    let mut found = Pictured::default();
    find(layout, pictures, layout.frame, 1., &mut found);
    found
}

/// Whether what is no paint of gpui's is asked of the node itself: to mix it into what is under it or
/// show that another way, grain, or a blur that grows.
fn is_filtered(node: &Node, has_children: bool) -> bool {
    let Some(effects) = node.effects() else {
        return mix(node).is_some();
    };
    let is_text = Lettering::of(node).is_some();
    let grows = |blur: &FeLayerBlur| blur.active && matches!(blur.blur, FeBlur::Progressive(_));
    sees(node, has_children).is_some()
        || effects.blur.as_ref().is_some_and(grows)
        || (!is_text && is_grainy(node))
}

/// Whether there is grain on the paint of a node.
pub fn is_grainy(node: &Node) -> bool {
    let is_painted = node.fills().is_some_and(Paints::is_visible) || matches!(node, Node::Image(_));
    let mut grains = node
        .effects()
        .into_iter()
        .flat_map(|effects| &effects.noises);
    is_painted && grains.any(|grain| grain.active)
}

/// Finds them in `id`, which is as `faint` as all round it make it.
fn find(layout: &Layout, pictures: &Pictures, id: NodeId, faint: f32, found: &mut Pictured) {
    let graph = &layout.scene.graph;
    let Some(node) = graph.get_node(&id).ok().filter(|node| node.active()) else {
        return;
    };
    let children = graph.get_children(&id).map_or(&[][..], Vec::as_slice);
    let is_box = is_a_box(node);
    let placed = layout.geometry.get_transform(&id).unwrap_or_default();
    let can_be = |part: &Part| {
        can_be_written(graph, pictures, id, *part)
            || (*part == Part::Whole && is_told_but_for_a_few(node, pictures, &placed))
    };
    let has_children = !children.is_empty() && !matches!(node, Node::BooleanOperation(_));
    let faint = faint * opacity(node);
    // A shadow is as dark under something faint as under anything else.
    let is_shaded = faint < 1. && {
        let mut shadows = node
            .effects()
            .into_iter()
            .flat_map(|effects| &effects.shadows);
        shadows.any(FilterShadowEffect::active)
    };
    let is_beyond = is_beyond(node) || is_shaded || is_filtered(node, has_children);
    let is_a_whole =
        is_seen_as_one(node) || (is_surface(node) && (faint < 1. || mix(node).is_some()));
    let is_put_together = (!is_box && is_beyond)
        || (line_of(node).is_none() && is_bent(&placed))
        || (has_children && is_a_whole)
        || loses_cut(layout, id);
    let whole = is_put_together.then_some(Part::Whole);
    let own = (is_box && is_beyond).then_some(Part::Own);
    if let Some(part) = whole.filter(can_be).or_else(|| own.filter(can_be)) {
        found.parts.insert(id, part);
    }
    if let Some(looks) = sees(node, has_children)
        && let Some(area) = needed(layout, id, looks)
    {
        if looks > 0.
            && found.get(&id) == Some(&Part::Own)
            && !node
                .effects()
                .is_some_and(|effects| effects.shadows.iter().any(FilterShadowEffect::active))
        {
            found.through.push((id, area));
        }
        let under = Under::of(layout, id, area);
        if !under.can_be_told(layout, pictures) {
            found.untold.insert(id);
        } else if under.is_open {
            found.open.push((id, under.area));
        }
    }
    if matches!(node, Node::BooleanOperation(_)) {
        // What stands in it is the shape it has, and is not seen by itself.
        return;
    }
    for child in children {
        find(layout, pictures, *child, faint, found);
    }
    for (from, at) in masked(graph, children) {
        let mut run = children[from..=at].iter();
        if run.all(|child| can_be_written(graph, pictures, *child, Part::Masked)) {
            found.parts.insert(children[at], Part::Masked);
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

/// Whether `part` of a node can be told in an SVG: every letter is in a face of the app's, and every
/// photo of a kind the app opens in an SVG, which another SVG is not.
pub fn can_be_written(graph: &SceneGraph, pictures: &Pictures, id: NodeId, part: Part) -> bool {
    let Some(node) = graph.get_node(&id).ok().filter(|node| node.active()) else {
        return true;
    };
    let is_alone = part == Part::Own || matches!(node, Node::BooleanOperation(_));
    let mut children = graph.get_children(&id).into_iter().flatten();
    glyphs::told(node, pictures.sets_letters) == Told::All
        && is_open(node, pictures)
        && (is_alone || children.all(|child| can_be_written(graph, pictures, *child, part)))
}

/// Whether a text that is `placed` so can be a picture by itself but for letters that no face of the
/// app has, which then stand over it: there they look as they are, and the others as they are asked to.
pub fn is_told_but_for_a_few(node: &Node, pictures: &Pictures, placed: &AffineTransform) -> bool {
    glyphs::told(node, pictures.sets_letters) == Told::Most
        && is_open(node, pictures)
        && !is_bent(placed)
}

/// Whether the app opens every photo of a node in an SVG.
fn is_open(node: &Node, pictures: &Pictures) -> bool {
    photos(node).all(|photo| {
        let photo = pictures.get(&photo.image);
        photo.is_none_or(|photo| svg::read(&photo).is_some())
    })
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

/// Whether something a node is painted with is mixed into what is under it.
pub fn mixes_paint(node: &Node) -> bool {
    let runs = match node {
        Node::AttributedText(node) => &node.attributed_string.runs[..],
        _ => &[],
    };
    let fills = runs.iter().filter_map(|run| run.fills.as_deref());
    let lines = runs.iter().filter_map(|run| run.strokes.as_deref());
    let own = node.fills().into_iter().chain(strokes(node));
    let mut all = own.map(|paints| &paints[..]).chain(fills).chain(lines);
    all.any(|paints| paint_mix(paints).is_some())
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

/// Whether some of what stands in `id` is not `held`, looked for down to the boxes that cut by
/// themselves, as `cuts` has it.
fn sticks_out(
    graph: &SceneGraph,
    id: NodeId,
    held: &impl Fn(NodeId, &Node) -> bool,
    cuts: &impl Fn(NodeId) -> bool,
) -> bool {
    let children = graph.get_children(&id).into_iter().flatten();
    { children }.any(|child| {
        let node = graph.get_node(child).ok().filter(|node| node.active());
        node.is_some_and(|node| {
            let ends_here = matches!(node, Node::Container(rec) if rec.clip) && cuts(*child);
            !held(*child, node) || (!ends_here && sticks_out(graph, *child, held, cuts))
        })
    })
}

/// Whether the box of `id` cuts off some of what stands in it, by more than half a point.
fn cuts_off(layout: &Layout, id: NodeId, node: &Node) -> bool {
    let world = |id: NodeId| layout.geometry.get_world_transform(&id).unwrap_or_default();
    let Some(own) = world(id).inverse() else {
        return false;
    };
    let room = Reach::of(layout, id);
    let held = |child: NodeId, _: &Node| {
        let placed = own.compose(&world(child));
        room.holds(Reach::of(layout, child).placed(&placed), 0.5)
    };
    matches!(node, Node::Container(rec) if rec.clip)
        && sticks_out(&layout.scene.graph, id, &held, &|_| true)
}

/// Whether anything of what is painted in the box of `id` shows past its edge, or may: the lines
/// round nodes, their shadows and the letters that hang out of their line too.
pub fn is_painted_past(laid: &Laid, id: NodeId) -> bool {
    /// Less than any screen shows, and more than two sums of the same lengths differ by.
    const NOTHING: f32 = 0.01;
    let (graph, geometry) = (&laid.scene.graph, &laid.geometry);
    let Some(own) = geometry.get_entry(&id) else {
        return true;
    };
    let room = Reach::from(own.absolute_bounding_box);
    let pictured = &laid.pictured;
    let is_picture = |id| matches!(pictured.get(&id), Some(Part::Whole | Part::Masked));
    // Whether what is `drawn` for a node `at` its place ends on the screen where the box it stands in
    // does, as `Painter::place` has it: a box that stands upright in that one, with no line or shadow
    // round it. A picture stands by itself, and all in it.
    let is_held = |child: NodeId, at: &GeometryEntry, drawn: Reach| {
        let around = graph.get_parent(&child);
        let holds_it = |at: &GeometryEntry| {
            let box_of_it = Reach::from(at.absolute_bounding_box);
            box_of_it.holds(drawn, NOTHING)
        };
        let is_in = { around }.and_then(|around| geometry.get_entry(&around));
        let within = std::iter::successors(around, |id| graph.get_parent(id));
        let is_printed = pictured.get(&child).is_some() || { within }
            .take_while(|around| *around != id)
            .any(is_picture);
        holds_it(at)
            && is_in.is_some_and(holds_it)
            && !is_turned(&at.absolute_transform)
            && !is_printed
    };
    let held = |child: NodeId, node: &Node| {
        let Some(at) = geometry.get_entry(&child) else {
            return false;
        };
        let holds = |reach: Reach| room.holds(reach, NOTHING);
        // What melts or casts a shadow as one does so from wherever it reaches. Where that is no
        // picture, all in it melts by itself, and no box in it cuts.
        let inner = graph.get_children(&child).map_or(0, Vec::len);
        let spreads = inner > 0
            && match is_picture(child) {
                true => is_surface(node) && laid.is_painted_past(child),
                false => node.effects().and_then(blur).is_some(),
            };
        let drawn = Reach::from(at.absolute_render_bounds);
        let past = drawn.past(at.absolute_bounding_box.into());
        let is_in = if let Some(line) = line_of(node) {
            let is_plain = node.effects().is_none_or(LayerEffects::is_empty);
            holds(line.reach(node, at).out(if is_plain { 0. } else { past }))
        } else if let Some(lines) = laid.lines(child) {
            glyphs::stand(&lines, node).all(|line| {
                let letters = Reach::from(line).out(line.height / 2.);
                holds(letters.placed(&at.absolute_transform).out(past))
            })
        } else {
            let is_held = is_held(child, at, drawn);
            holds(
                drawn.longer(drawn.size().map(|long| match is_held && long >= OFF_AFAR {
                    true => 0.,
                    false => OFF_AFAR,
                })),
            )
        };
        is_in && !spreads
    };
    // gpui cuts to a box that stands upright on the screen, and a picture to any.
    let cuts = |child: NodeId| {
        let world = geometry.get_world_transform(&child).unwrap_or_default();
        is_picture(child) || !is_turned(&world)
    };
    is_turned(&own.absolute_transform) || sticks_out(graph, id, &held, &cuts)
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

/// Whether nothing is seen through a box so filled.
pub fn is_opaque(fills: &Paints) -> bool {
    paint_mix(fills.iter()).is_none()
        && fills.iter().any(
            |paint| matches!(paint, Paint::Solid(solid) if paint.visible() && solid.color.a == 255),
        )
}

/// Whether a node is more than moved and turned where it stands.
pub fn is_bent(placed: &AffineTransform) -> bool {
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
        let takes = |corner: Corner| corner.taken([FRAC_1_SQRT_2; 2]) > 0.1;
        cut.corners(shown).into_iter().any(takes)
    })
}

/// Whether a shadow begins further in than the edge it falls in from. Its corners are then as round
/// as the box's, and gpui has them less round.
fn falls_in_wide(shadow: &FilterShadowEffect) -> bool {
    matches!(shadow, FilterShadowEffect::InnerShadow(shadow) if shadow.active && shadow.spread != 0.)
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
                    || (is_round && effects.shadows.iter().any(falls_in_wide))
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
