//! A node's closed areas, in its own space until its children have been combined, then in
//! screen points. An aligned stroke is the part of a double-width stroke on the requested side.
use super::*;
use grida::cg::types::{BooleanPathOperation, StrokeMiterLimit};
use grida::shape::{self, OrthogonalSmoothRRectShape, RRectShape, RectShape};
use grida::vectornetwork::{PiecewiseVectorNetworkGeometry, VectorNetwork};
use path_geometry::{Area, Bordered, Operation, Side};
use skia_safe::{Path, PathFillType, RRect};

pub(super) fn box_path(
    area: Rectangle,
    corner_radius: RectangularCornerRadius,
    corner_smoothing: CornerSmoothing,
) -> Path {
    let Rectangle { width, height, .. } = area;
    if corner_radius.is_zero() {
        return Path::from(&RectShape { width, height });
    }
    if corner_smoothing.is_zero() {
        return shape::build_rrect_path(&RRectShape {
            width,
            height,
            corner_radius,
        });
    }
    shape::build_orthogonal_smooth_rrect_path(&OrthogonalSmoothRRectShape {
        width,
        height,
        corner_radius,
        corner_smoothing,
    })
}

/// The box of a node whose corners are arcs, as Grida has it.
pub(super) fn round_box(area: Rectangle, skin: &Skin<'_>) -> Option<RRect> {
    let Rectangle { width, height, .. } = area;
    let is_round = skin.radius.is_zero() || skin.smoothing.is_zero();
    is_round.then(|| {
        shape::build_rrect(&RRectShape {
            width,
            height,
            corner_radius: skin.radius,
        })
    })
}

impl Skin<'_> {
    /// The line round the box, as wide on every side.
    pub(super) fn line(&self) -> Line<'_> {
        Line {
            fills: None,
            strokes: self.strokes,
            width: match self.width {
                StrokeWidth::Uniform(width) => *width,
                _ => 0.,
            },
            align: self.style.stroke_align,
            cap: self.style.stroke_cap,
            join: self.style.stroke_join,
            miter: self.style.stroke_miter_limit.value(),
            dash: self.dashes(),
            markers: [Mark::None; 2],
            opacity: self.opacity,
        }
    }

    pub(super) fn traced(&self) -> bool {
        let stroke = matches!(self.width, StrokeWidth::Uniform(w) if *w > 0.);
        let dashed = self
            .style
            .stroke_dash_array
            .as_ref()
            .is_some_and(|dash| !dash.is_empty());
        let overlap = self.opacity < 1. && self.style.stroke_align != StrokeAlign::Outside;
        shaped(self.radius, self.smoothing)
            || stroke && (dashed || overlap) && self.strokes.is_visible()
    }
}

pub(super) fn profile(node: &Node, path: &Path) -> Option<Path> {
    let Node::Vector(vector) = node else {
        return None;
    };
    let profile = vector.stroke_width_profile.as_ref()?;
    let finite = profile.base.is_finite()
        && profile
            .stops
            .iter()
            .all(|s| s.u.is_finite() && s.r.is_finite());
    if !finite {
        return None;
    }
    let network = match vector.corner_radius > 0. {
        true => VectorNetwork::from(path),
        false => vector.network.clone(),
    };
    let geometry = PiecewiseVectorNetworkGeometry::new(network.vertices, network.segments).ok()?;
    const SAMPLES_PER_SEGMENT: usize = 40;
    Some(
        shape::stroke_varwidth::create_variable_width_stroke_from_geometry(
            geometry,
            profile.clone(),
            SAMPLES_PER_SEGMENT,
        ),
    )
}

impl Painter<'_> {
    fn operand(&self, id: NodeId) -> Option<Area> {
        let node = self.drawing.scene.graph.get_node(&id).ok()?;
        if matches!(node, Node::Tray(_)) {
            // Grida combines none, though it has the shape of a box.
            return None;
        }
        let path = self.shape(id, node)?;
        if path.is_empty() {
            return Some(Area::default());
        }
        let at = self.drawing.geometry.get_transform(&id)?;
        let outline = outline::of(&path, &at, self.scale)?;
        Area::of(&outline.segments, path.fill_type() == PathFillType::EvenOdd)
    }

    pub(super) fn shape(&self, id: NodeId, node: &Node) -> Option<Path> {
        let bounds = self.drawing.laid.get(&id);
        let area = Rectangle {
            x: 0.,
            y: 0.,
            width: bounds.map_or(0., |b| b.width),
            height: bounds.map_or(0., |b| b.height),
        };
        let rec = match node {
            Node::BooleanOperation(rec) => rec,
            Node::Container(rec) => {
                return Some(box_path(area, rec.corner_radius, rec.corner_smoothing));
            }
            Node::Tray(rec) => {
                return Some(box_path(area, rec.corner_radius, rec.corner_smoothing));
            }
            Node::Image(rec) => {
                return Some(box_path(area, rec.corner_radius, rec.corner_smoothing));
            }
            Node::Error(rec) => {
                return Some(Path::from(&RectShape {
                    width: rec.size.width,
                    height: rec.size.height,
                }));
            }
            Node::Rectangle(_)
            | Node::Ellipse(_)
            | Node::Polygon(_)
            | Node::RegularPolygon(_)
            | Node::RegularStarPolygon(_)
            | Node::Line(_)
            | Node::Path(_)
            | Node::Vector(_) => {
                return Some(build_shape(node, &area).to_path());
            }
            _ => return None,
        };
        let operation = match rec.op {
            BooleanPathOperation::Union => Operation::Union,
            BooleanPathOperation::Intersection => Operation::Intersect,
            BooleanPathOperation::Difference => Operation::Difference,
            BooleanPathOperation::Xor => Operation::Xor,
        };
        let children = self.drawing.scene.graph.get_children(&id)?;
        let (&first, more) = children.split_first()?;
        let mut area = self.operand(first)?;
        for &child in more {
            area = area.combine(&self.operand(child)?, operation);
        }
        let mut path = Path::new();
        let local = |[x, y]: [f32; 2]| (x / self.scale, y / self.scale);
        for step in area.path() {
            match step {
                CanvasSegment::Move(p) => path.move_to(local(p)),
                CanvasSegment::Line(p) => path.line_to(local(p)),
                CanvasSegment::Close => path.close(),
                _ => return None,
            };
        }
        Some(match rec.corner_radius {
            Some(r) if r > 0. => shape::build_corner_radius_path(&path, r),
            _ => path,
        })
    }

    pub(super) fn traced_box(&self, place: Div, area: Rectangle, skin: &Skin<'_>) -> Div {
        let path = box_path(area, skin.radius, skin.smoothing);
        let solid = solid_stack(skin.fills);
        let mut place = place;
        if !solid {
            let fill = Fill {
                area,
                shown: area,
                printed: area,
                coverage: 1.,
                radii: corners(&skin.radius),
            };
            place = place.children(
                skin.fills
                    .iter()
                    .filter(|p| p.visible())
                    .filter_map(|p| self.layer(p, &fill)),
            );
        }
        let line = Line {
            fills: solid.then_some(skin.fills),
            ..skin.line()
        };
        let border = self.line(&path, line, &AffineTransform::identity(), None);
        let place = place.children(border);
        if matches!(skin.width, StrokeWidth::Rectangular(_)) {
            return place.children(self.stroke(area, corners(&skin.radius), skin));
        }
        place
    }

    pub(super) fn line(
        &self,
        path: &Path,
        line: Line<'_>,
        placed: &AffineTransform,
        profile: Option<&Path>,
    ) -> Option<Div> {
        let mut traced = outline::of(path, placed, self.scale)?;
        let variable = profile.and_then(|p| outline::of(p, placed, self.scale));
        if let Some(edge) = &variable {
            for axis in 0..2 {
                traced.from[axis] = traced.from[axis].min(edge.from[axis]);
                traced.to[axis] = traced.to[axis].max(edge.to[axis]);
            }
        }
        let fill = line.fills.and_then(layered);
        let (width, coverage) = match &variable {
            Some(_) => (0., 1.),
            None => ink(line.width * self.scale),
        };
        let hue = layered(line.strokes).filter(|_| variable.is_some() || width > 0.);
        let stroke = hue.map(|color| CanvasStroke {
            color: color.opacity(coverage),
            width,
            cap: cap(line.cap),
            join: join(line.join),
            dash: line.dash.iter().map(|dash| dash * self.scale).collect(),
            dash_offset: 0,
        });
        let invisible = fill.is_none() && stroke.is_none();
        if invisible {
            return None;
        }
        let marked = line.markers.iter().any(Mark::has_marker);
        let reach = match marked {
            true => 3. * 0.85 * 2.,
            false if line.join == StrokeJoin::Miter => match line.align {
                StrokeAlign::Outside => REACH.max(line.miter),
                StrokeAlign::Center => REACH.max(line.miter / 2.),
                StrokeAlign::Inside => REACH,
            },
            false => REACH,
        };
        let reach = stroke.as_ref().map_or(1., |s| 1. + s.width * reach);
        let from = traced.from.map(|edge| (edge - reach).floor());
        let to = traced.to.map(|edge| (edge + reach).ceil());
        let segments = outline::moved(traced.segments, from.map(|edge| -edge));
        let ends = (marked && stroke.is_some())
            .then(|| outline::marked(&segments, line.markers, line.width * self.scale))
            .flatten();
        let draw = |segments, fill, stroke| CanvasCommand::Draw {
            shape: CanvasShape::Path(segments),
            fill,
            even_odd: path.fill_type() == skia_safe::PathFillType::EvenOdd,
            stroke,
        };
        let shown = canvas().size_full();
        let align = match path.is_last_contour_closed() {
            true => line.align,
            false => StrokeAlign::Center,
        };
        let even_odd = path.fill_type() == PathFillType::EvenOdd;
        let overlap = line.opacity < 1. && fill.is_some() && align != StrokeAlign::Outside;
        let miter = line.join == StrokeJoin::Miter && line.miter != StrokeMiterLimit::DEFAULT_VALUE;
        let needs_area = align != StrokeAlign::Center || overlap || miter || variable.is_some();
        let shown = match ends {
            Some(ends) => {
                let ground = fill.map(|color| draw(segments, Some(color), None));
                let stroke = CanvasStroke {
                    cap: CanvasLineCap::Butt,
                    ..stroke?
                };
                let tips = ends.tips.into_iter().map(|tip| match tip.is_open {
                    true => {
                        let lines = CanvasStroke {
                            join: CanvasLineJoin::Miter,
                            dash: Vec::new(),
                            ..stroke.clone()
                        };
                        draw(tip.path, None, Some(lines))
                    }
                    false => draw(tip.path, Some(stroke.color), None),
                });
                let shaft = draw(ends.shaft, None, Some(stroke.clone()));
                shown.draw(ground.into_iter().chain([shaft]).chain(tips))
            }
            None if needs_area && stroke.is_some() => {
                let stroke = stroke?;
                let color = stroke.color;
                let parts = match variable {
                    Some(edge) => {
                        let edge = outline::moved(edge.segments, from.map(|v| -v));
                        Bordered::of(segments, even_odd, edge, Side::Center, overlap)?
                    }
                    None => {
                        let side = match align {
                            StrokeAlign::Inside => Side::Inside,
                            StrokeAlign::Center => Side::Center,
                            StrokeAlign::Outside => Side::Outside,
                        };
                        Bordered::stroke(segments, even_odd, stroke, line.miter, side, overlap)?
                    }
                };
                shown.draw(colored(parts, fill, color))
            }
            None => shown.draw([draw(segments, fill, stroke)]),
        };
        let place = div()
            .absolute()
            .left(px(from[0]))
            .top(px(from[1]))
            .w(px(to[0] - from[0]))
            .h(px(to[1] - from[1]));
        Some(place.child(shown))
    }
}

fn colored(
    parts: Bordered,
    fill: Option<Hsla>,
    stroke: Hsla,
) -> impl Iterator<Item = CanvasCommand> {
    [
        (parts.body, parts.even_odd, fill),
        (parts.both, false, fill.map(|body| over(body, stroke))),
        (parts.edge, false, Some(stroke)),
    ]
    .into_iter()
    .filter_map(|(path, even_odd, paint)| {
        if path.is_empty() {
            return None;
        }
        Some(CanvasCommand::Draw {
            shape: CanvasShape::Path(path),
            even_odd,
            fill: Some(paint?),
            stroke: None,
        })
    })
}
