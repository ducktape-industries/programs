//! What of a frame Grida would draw and gpui is not asked to, for whoever looks to be told of it.
use std::collections::BTreeSet;

use super::glyphs::{self, Told};
use super::paint::{
    Cut, Part, Pictured, can_be_written, corners, is_a_box, is_beyond, is_grainy, is_opaque,
    is_surface, loses_corner, loses_cut, masked, mix, mixes_paint, photos, sees, shaped, strokes,
};
use super::{Layout, Pictures, letters};
use grida::cg::fe::{FeBlur, FeLayerBlur, LayerEffects};
use grida::cg::types::{BlendMode, ImageFilters, Paint, Paints, TextStyleRec};
use grida::node::schema::{Node, NodeId};

/// Something a frame has and is shown without.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LeftOut {
    Unread,
    Axes,
    Blur,
    Clips,
    Documents,
    Edges,
    Layers,
    Paint,
    Shading,
    Transforms,
    Masks,
    Blends,
    Backdrops,
    Glass,
    Noise,
    Pictures,
    Shadows,
}

impl LeftOut {
    pub fn name(self) -> &'static str {
        match self {
            LeftOut::Unread => say!(left_out_unread),
            LeftOut::Axes => say!(left_out_axes),
            LeftOut::Blur => say!(left_out_blur),
            LeftOut::Clips => say!(left_out_clips),
            LeftOut::Documents => say!(left_out_documents),
            LeftOut::Edges => say!(left_out_edges),
            LeftOut::Layers => say!(left_out_layers),
            LeftOut::Paint => say!(left_out_paint),
            LeftOut::Shading => say!(left_out_shading),
            LeftOut::Transforms => say!(left_out_transforms),
            LeftOut::Masks => say!(left_out_masks),
            LeftOut::Blends => say!(left_out_blends),
            LeftOut::Backdrops => say!(left_out_backdrops),
            LeftOut::Glass => say!(left_out_glass),
            LeftOut::Noise => say!(left_out_noise),
            LeftOut::Pictures => say!(left_out_pictures),
            LeftOut::Shadows => say!(left_out_shadows),
        }
    }
}

/// What a node is drawn in.
#[derive(Clone, Copy, Default)]
pub struct Around<'a> {
    /// Whether it is part of a picture of more than itself, in which an SVG says all that it can.
    is_picture: bool,
    /// The boxes round whose corners it is cut, where they stand on the canvas.
    cuts: &'a [Cut],
}

/// What the children of a node are drawn in.
pub struct Within<'a> {
    around: Around<'a>,
    cuts: Vec<Cut>,
    /// The runs of them that are one picture with the mask at the end of each.
    masked: Vec<(usize, usize)>,
}

impl Within<'_> {
    pub fn around(&self, at: usize) -> Around<'_> {
        let mut runs = self.masked.iter();
        let is_masked = runs.any(|(from, mask)| (*from..=*mask).contains(&at));
        let is_picture = self.around.is_picture || is_masked;
        Around {
            is_picture,
            cuts: if is_picture { &[] } else { &self.cuts },
        }
    }
}

/// Notes what the paper leaves out of this node, and answers what its children stand in.
pub fn of<'a>(
    layout: &Layout,
    (pictures, pictured): (&Pictures, &Pictured),
    (id, node): (NodeId, &Node),
    children: &[NodeId],
    around: Around<'a>,
    found: &mut BTreeSet<LeftOut>,
) -> Within<'a> {
    let graph = &layout.scene.graph;
    let geometry = layout.geometry.get_entry(&id);
    let part = pictured.get(&id);
    let is_whole = around.is_picture || part == Some(&Part::Whole);
    // A few letters of a text may stand over its picture as they are.
    let is_whole = is_whole && glyphs::told(node, pictures.sets_letters) == Told::All;
    let is_drawn = is_whole || part == Some(&Part::Own);
    let none = LayerEffects::new();
    let effects = node.effects().unwrap_or(&none);
    let is_a_box = is_a_box(node);
    if photos(node).any(|photo| is_toned(&photo.filters)) {
        found.insert(LeftOut::Pictures);
    }
    if !is_drawn && (!is_a_box || is_beyond(node)) {
        let paints = { node.fills().into_iter() }.chain(strokes(node));
        found.extend(paints.flat_map(Paints::iter).filter_map(missing));
    }
    match node {
        Node::TextSpan(text) => {
            typeface(&text.text_style, is_drawn, found);
            if !is_drawn {
                edges(&text.strokes, text.stroke_width, found);
            }
        }
        Node::AttributedText(text) => {
            typeface(&text.default_style, is_drawn, found);
            for run in &text.attributed_string.runs {
                typeface(&run.style, is_drawn, found);
            }
            if !is_drawn {
                edges(&text.strokes, text.stroke_width, found);
                for run in &text.attributed_string.runs {
                    found.extend(run.fills.iter().flatten().filter_map(missing));
                    if let Some(stroke) = &run.strokes {
                        edges(stroke, run.stroke_width.unwrap_or(text.stroke_width), found);
                    }
                }
            }
        }
        Node::MarkdownEmbed(_) | Node::HTMLEmbed(_) => {
            found.insert(LeftOut::Documents);
        }
        Node::Error(_) => {
            found.insert(LeftOut::Unread);
        }
        _ => {}
    }
    let frame = matches!(node, Node::Container(_) | Node::Group(_) | Node::Tray(_));
    let grouped = frame && !children.is_empty();
    let rigid_only = is_a_box
        || matches!(
            node,
            Node::Group(_) | Node::TextSpan(_) | Node::AttributedText(_)
        );
    if let Some(at) = geometry.filter(|_| rigid_only && !is_whole) {
        let [[a, c, _], [b, d, _]] = at.transform.matrix;
        let distorted = (a - d).abs() > f32::EPSILON
            || (b + c).abs() > f32::EPSILON
            || (a * d - b * c - 1.).abs() > 4. * f32::EPSILON;
        if distorted {
            found.insert(LeftOut::Transforms);
        }
    }
    // An effect of a box is one of all that stands in it.
    let is_all_drawn = is_whole || (is_drawn && !grouped);
    let shadow = effects.shadows.iter().any(|shadow| shadow.active()) && !is_all_drawn;
    let blurs = |blur: &FeLayerBlur| {
        let grows = matches!(blur.blur, FeBlur::Progressive(_));
        blur.active && !is_all_drawn && (grows || !is_a_box || grouped)
    };
    let is_text = matches!(node, Node::TextSpan(_) | Node::AttributedText(_));
    // How a node shows what is under it is its own box's, but for what has an effect of them all.
    let is_told = is_whole || (is_drawn && !(grouped && is_surface(node)));
    if sees(node, grouped).is_some() && (!is_told || pictured.is_untold(id)) {
        found.insert(shows(node));
    }
    let has = [
        (LeftOut::Blur, effects.blur.as_ref().is_some_and(blurs)),
        (LeftOut::Layers, shadow && node.opacity() < 1.),
        (
            LeftOut::Masks,
            node.mask().is_some() && !around.is_picture && part != Some(&Part::Masked),
        ),
        (LeftOut::Noise, is_grainy(node) && !is_text && !is_drawn),
        (
            LeftOut::Shadows,
            shadow && (!is_a_box || (grouped && !node.fills().is_some_and(is_opaque))),
        ),
    ];
    found.extend(
        has.into_iter()
            .filter(|(_, has)| *has)
            .map(|(what, _)| what),
    );
    let mut cuts = around.cuts.to_vec();
    if let Node::Container(frame) = node
        && grouped
        && frame.clip
        && !is_whole
    {
        let is_shaped = shaped(frame.corner_radius, frame.corner_smoothing);
        if is_shaped || loses_cut(layout, id) {
            found.insert(LeftOut::Clips);
        }
        let is_round = !frame.corner_radius.is_zero();
        cuts.extend(
            { geometry.filter(|_| is_round) }
                .map(|at| Cut::of(at.absolute_bounding_box, corners(&frame.corner_radius))),
        );
    }
    if let Some(at) = geometry.filter(|_| !around.cuts.is_empty()) {
        // An upright box is cut round by itself, and what can be written is a picture there.
        let is_a_place = is_a_box || matches!(node, Node::Group(_));
        let is_cut = is_a_place && at.transform.rotation() == 0.;
        let (lines, placed) = (layout.lines(id), &at.absolute_transform);
        let missed = !is_cut
            && loses_corner(layout, (id, node), lines.as_deref(), placed, around.cuts)
            && !can_be_written(graph, pictures, id, Part::Whole);
        if missed {
            found.insert(LeftOut::Clips);
        }
    }
    let mut runs = masked(graph, children);
    runs.retain(|(_, mask)| pictured.get(&children[*mask]) == Some(&Part::Masked));
    Within {
        around: Around {
            is_picture: is_whole,
            ..around
        },
        cuts,
        masked: runs,
    }
}

/// How a node that shows what is under it does.
pub fn shows(node: &Node) -> LeftOut {
    let effects = node.effects();
    let is_text = matches!(node, Node::TextSpan(_) | Node::AttributedText(_));
    let has_glass = { effects.and_then(|effects| effects.glass.as_ref()) }
        .is_some_and(|glass| glass.active && !is_text);
    let has_backdrop = { effects.and_then(|effects| effects.backdrop_blur.as_ref()) }
        .is_some_and(|blur| blur.active);
    match mix(node).is_some() {
        false if has_glass => LeftOut::Glass,
        false if has_backdrop => LeftOut::Backdrops,
        false if !mixes_paint(node) => LeftOut::Noise,
        _ => LeftOut::Blends,
    }
}

/// Whether a picture is asked to be toned in a way no SVG says.
fn is_toned(filters: &ImageFilters) -> bool {
    filters.highlights != 0. || filters.shadows != 0.
}

/// What of a paint is not seen on a node that is no picture.
fn missing(paint: &Paint) -> Option<LeftOut> {
    Some(match paint {
        _ if !paint.visible() => return None,
        _ if paint.blend_mode() != BlendMode::Normal => LeftOut::Blends,
        Paint::Solid(_) => return None,
        Paint::Image(_) => LeftOut::Paint,
        _ => LeftOut::Shading,
    })
}

fn edges(strokes: &Paints, width: f32, found: &mut BTreeSet<LeftOut>) {
    let drawn = width > 0. && strokes.is_visible();
    if drawn {
        found.insert(LeftOut::Edges);
    }
}

fn typeface(style: &TextStyleRec, is_drawn: bool, found: &mut BTreeSet<LeftOut>) {
    if letters::is_varied(style) && !is_drawn {
        found.insert(LeftOut::Axes);
    }
}
