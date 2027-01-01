//! What of a frame Grida would draw and gpui is not asked to, for whoever looks to be told of it.
use std::collections::BTreeSet;

use super::Layout;
use grida::cg::alignment::Alignment;
use grida::cg::types::{
    BlendMode, ImageFilters, ImagePaint, ImagePaintFit, LayerBlendMode, Paint, Paints, Radius,
    RectangularCornerRadius, TextStyleRec,
};
use grida::math2::rect::Rectangle;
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
    Gradients,
    Hues,
    Ink,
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
            LeftOut::Gradients => say!(left_out_gradients),
            LeftOut::Hues => say!(left_out_hues),
            LeftOut::Ink => say!(left_out_ink),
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

/// Notes what the paper leaves out of this node and passes its rounded cut to its children.
pub(super) fn of<'a>(
    layout: &Layout,
    id: &NodeId,
    node: &Node,
    has_children: bool,
    corners: Option<&'a Corners<'a>>,
    found: &mut BTreeSet<LeftOut>,
) -> Option<Corners<'a>> {
    let is_blended = !matches!(
        node.blend_mode(),
        LayerBlendMode::PassThrough | LayerBlendMode::Blend(BlendMode::Normal)
    );
    let is_a_box = matches!(
        node,
        Node::Container(_) | Node::Rectangle(_) | Node::Image(_) | Node::Tray(_)
    );
    let shaped = match node {
        Node::Rectangle(r) => super::paint::shaped(r.corner_radius, r.corner_smoothing),
        Node::Container(r) => super::paint::shaped(r.corner_radius, r.corner_smoothing),
        Node::Image(r) => super::paint::shaped(r.corner_radius, r.corner_smoothing),
        Node::Tray(r) => super::paint::shaped(r.corner_radius, r.corner_smoothing),
        _ => false,
    };
    if let Node::Image(image) = node {
        if is_changed(&image.fill) {
            found.insert(LeftOut::Pictures);
        }
        if shaped {
            found.insert(LeftOut::Clips);
        }
    }
    if let Some(fills) = node.fills() {
        paints(
            fills.as_slice(),
            if is_a_box {
                Surface::Box { shaped }
            } else {
                Surface::Shape
            },
            found,
        );
    }
    if let Some(lines) = strokes(node) {
        paints(lines.as_slice(), Surface::Stroke, found);
    }
    match node {
        Node::TextSpan(text) => {
            typeface(&text.text_style, found);
            edges(&text.strokes, text.stroke_width, found);
        }
        Node::AttributedText(text) => {
            typeface(&text.default_style, found);
            edges(&text.strokes, text.stroke_width, found);
            for run in &text.attributed_string.runs {
                typeface(&run.style, found);
                if let Some(fill) = &run.fills {
                    paints(fill, Surface::Shape, found);
                }
                if let Some(stroke) = &run.strokes {
                    edges(stroke, run.stroke_width.unwrap_or(text.stroke_width), found);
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
    let grouped = frame && has_children;
    let geometry = layout.geometry.get_entry(id);
    let rigid_only = is_a_box
        || matches!(
            node,
            Node::Group(_) | Node::TextSpan(_) | Node::AttributedText(_)
        );
    if let Some(at) = geometry.filter(|_| rigid_only) {
        let [[a, c, _], [b, d, _]] = at.transform.matrix;
        let distorted = (a - d).abs() > f32::EPSILON
            || (b + c).abs() > f32::EPSILON
            || (a * d - b * c - 1.).abs() > 4. * f32::EPSILON;
        if distorted {
            found.insert(LeftOut::Transforms);
        }
    }
    let mut shadow = false;
    if let Some(effects) = node.effects() {
        shadow = effects.shadows.iter().any(|shadow| shadow.active());
        if effects.blur.as_ref().is_some_and(|b| b.active) {
            found.insert(LeftOut::Blur);
        }
        if effects.backdrop_blur.as_ref().is_some_and(|b| b.active) {
            found.insert(LeftOut::Backdrops);
        }
        if effects.glass.as_ref().is_some_and(|g| g.active) {
            found.insert(LeftOut::Glass);
        }
        if effects.noises.iter().any(|noise| noise.active) {
            found.insert(LeftOut::Noise);
        }
    }
    let missed_shadow = shadow && (!is_a_box || grouped);
    if missed_shadow {
        found.insert(LeftOut::Shadows);
    }
    let layers = (grouped || shadow) && node.opacity() < 1.;
    if layers {
        found.insert(LeftOut::Layers);
    }
    if node.mask().is_some() {
        found.insert(LeftOut::Masks);
    }
    if is_blended {
        found.insert(LeftOut::Blends);
    }
    let at = geometry?;
    if let Some(cut) = corners {
        let box_or_group = is_a_box || matches!(node, Node::Group(_));
        let cut_by_painter = box_or_group && at.transform.rotation() == 0.;
        let missed = !cut_by_painter && cut.crosses(at.absolute_render_bounds);
        if missed {
            found.insert(LeftOut::Clips);
        }
    }
    let Node::Container(frame) = node else {
        return None;
    };
    let clipping = grouped && frame.clip;
    if !clipping {
        return None;
    }
    let missed_cut = at.absolute_transform.rotation() != 0. || shaped;
    if missed_cut {
        found.insert(LeftOut::Clips);
    }
    let radii = frame.corner_radius;
    (!radii.is_zero()).then_some(Corners {
        area: at.absolute_bounding_box,
        radii,
        outer: corners,
    })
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
        Node::BooleanOperation(node) => &node.strokes,
        _ => return None,
    })
}

enum Surface {
    Box { shaped: bool },
    Shape,
    Stroke,
}

fn paints(paints: &[Paint], surface: Surface, found: &mut BTreeSet<LeftOut>) {
    for paint in paints.iter().filter(|paint| paint.visible()) {
        if paint.blend_mode() != BlendMode::Normal {
            found.insert(LeftOut::Blends);
        }
        let missed_corner =
            matches!(surface, Surface::Box { shaped: true }) && !matches!(paint, Paint::Solid(_));
        if missed_corner {
            found.insert(LeftOut::Clips);
        }
        let missing = match paint {
            Paint::Solid(_) => continue,
            Paint::Image(picture) => match surface {
                Surface::Box { .. } if is_changed(picture) => LeftOut::Pictures,
                Surface::Box { .. } => continue,
                _ => LeftOut::Paint,
            },
            _ => match surface {
                Surface::Box { .. } => LeftOut::Gradients,
                Surface::Shape => LeftOut::Shading,
                Surface::Stroke => LeftOut::Hues,
            },
        };
        found.insert(missing);
    }
}

fn edges(strokes: &Paints, width: f32, found: &mut BTreeSet<LeftOut>) {
    let drawn = width > 0. && strokes.is_visible();
    if drawn {
        found.insert(LeftOut::Edges);
    }
}

fn typeface(style: &TextStyleRec, found: &mut BTreeSet<LeftOut>) {
    let changed = style.font_width.is_some_and(|width| width != 100.)
        || style
            .font_variations
            .as_ref()
            .is_some_and(|axes| !axes.is_empty());
    if changed {
        found.insert(LeftOut::Axes);
    }
    if style.text_decoration.as_ref().is_some_and(|d| {
        d.text_decoration_line == grida::cg::types::TextDecorationLine::Underline
            && d.text_decoration_skip_ink.unwrap_or(true)
    }) {
        found.insert(LeftOut::Ink);
    }
}

/// The rounded corners `Painter::children` passes through boxes to their descendants.
pub(super) struct Corners<'a> {
    area: Rectangle,
    radii: RectangularCornerRadius,
    outer: Option<&'a Self>,
}

impl Corners<'_> {
    fn crosses(&self, child: Rectangle) -> bool {
        let left = child.x - self.area.x;
        let top = child.y - self.area.y;
        let right = self.area.width - left - child.width;
        let bottom = self.area.height - top - child.height;
        let outside = left >= self.area.width
            || top >= self.area.height
            || right >= self.area.width
            || bottom >= self.area.height;
        if outside {
            return false;
        }
        let cut = |x: f32, y: f32, r: Radius| {
            let clear = x >= r.rx || y >= r.ry || r.rx <= 0. || r.ry <= 0.;
            if clear {
                return false;
            }
            let dx = 1. - x.max(0.) / r.rx;
            let dy = 1. - y.max(0.) / r.ry;
            dx * dx + dy * dy > 1.
        };
        cut(left, top, self.radii.tl)
            || cut(right, top, self.radii.tr)
            || cut(right, bottom, self.radii.br)
            || cut(left, bottom, self.radii.bl)
            || self.outer.is_some_and(|outer| outer.crosses(child))
    }
}
