//! A node's closed areas, in its own space until its children have been combined, then in
//! screen points. An aligned stroke is the part of a double-width stroke on the requested side.
use super::*;
use grida::cg::types::{BooleanPathOperation, StrokeMiterLimit};
use grida::shape::{self, OrthogonalSmoothRRectShape, RRectShape, RectShape};
use grida::vectornetwork::{PiecewiseVectorNetworkGeometry, VectorNetwork};
use path_geometry::{Area, Bordered, Operation, Side};
use skia_safe::{Path, PathFillType};

fn box_path(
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

impl Skin<'_> {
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
            strokes: skin.strokes,
            width: match skin.width {
                StrokeWidth::Uniform(w) => *w,
                _ => 0.,
            },
            align: skin.style.stroke_align,
            cap: skin.style.stroke_cap,
            join: skin.style.stroke_join,
            miter: skin.style.stroke_miter_limit.value(),
            dash: skin.dashes(),
            markers: [Mark::None; 2],
            opacity: skin.opacity,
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
        let ends = match (marked, &stroke, hue) {
            (true, Some(stroke), Some(color)) => outline::marked(
                &segments,
                line.markers,
                line.width * self.scale,
                stroke,
                color,
            ),
            _ => None,
        };
        let draw = |segments, fill, stroke| CanvasCommand::Draw {
            shape: CanvasShape::Path(segments),
            fill,
            even_odd: path.fill_type() == skia_safe::PathFillType::EvenOdd,
            stroke,
        };
        let hues = seen(line.strokes).and_then(gradient::hues).and_then(|hue| {
            let back = placed.inverse()?;
            let bounds = path.bounds();
            Some(move |[x, y]: [f32; 2]| {
                let at = [(x + from[0]) / self.scale, (y + from[1]) / self.scale];
                let at = gradient::put(&back, at);
                let of_the_box = [
                    (at[0] - bounds.left) / bounds.width().max(f32::MIN_POSITIVE),
                    (at[1] - bounds.top) / bounds.height().max(f32::MIN_POSITIVE),
                ];
                self::color(hue(of_the_box)).opacity(coverage)
            })
        });
        let shown = canvas().size_full();
        let align = match path.is_last_contour_closed() {
            true => line.align,
            false => StrokeAlign::Center,
        };
        let even_odd = path.fill_type() == PathFillType::EvenOdd;
        let overlap = line.opacity < 1. && fill.is_some() && align != StrokeAlign::Outside;
        let miter = line.join == StrokeJoin::Miter && line.miter != StrokeMiterLimit::DEFAULT_VALUE;
        let dashed_gradient = hues.is_some() && !line.dash.is_empty();
        let needs_area = align != StrokeAlign::Center
            || overlap
            || miter
            || variable.is_some()
            || dashed_gradient;
        let size = [to[0] - from[0], to[1] - from[1]];
        let shown = match (ends, stroke, hues) {
            (Some(ends), stroke, _) => {
                let ground = fill.map(|color| draw(segments, Some(color), None));
                let shaft = stroke.map(|mut stroke| {
                    stroke.cap = CanvasLineCap::Butt;
                    draw(ends.shaft, None, Some(stroke))
                });
                shown.draw(ground.into_iter().chain(shaft).chain(ends.marks))
            }
            (None, Some(stroke), hues) if needs_area => {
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
                shown.draw(colored(parts, fill, color, hues, size)?)
            }
            (None, Some(stroke), Some(hues)) => {
                let edge = in_hues(&segments, &stroke, hues);
                let ground = fill.map(|color| draw(segments, Some(color), None));
                shown.draw(ground.into_iter().chain(edge))
            }
            (None, stroke, _) => shown.draw([draw(segments, fill, stroke)]),
        };
        let place = div()
            .absolute()
            .left(px(from[0]))
            .top(px(from[1]))
            .w(px(size[0]))
            .h(px(size[1]));
        Some(place.child(shown))
    }
}

fn colored(
    parts: Bordered,
    fill: Option<Hsla>,
    stroke: Hsla,
    hues: Option<impl Fn([f32; 2]) -> Hsla>,
    size: [f32; 2],
) -> Option<Vec<CanvasCommand>> {
    let mut commands = Vec::new();
    let mut paint = |path: Vec<CanvasSegment>, even_odd, color| {
        if !path.is_empty() {
            commands.push(CanvasCommand::Draw {
                shape: CanvasShape::Path(path),
                even_odd,
                fill: Some(color),
                stroke: None,
            });
        }
    };
    if let Some(color) = fill {
        paint(parts.body, parts.even_odd, color);
    }
    for (path, under) in [(parts.both, fill), (parts.edge, None)] {
        if path.is_empty() {
            continue;
        }
        let ink = |top| under.map_or(top, |body| over(body, top));
        match &hues {
            None => paint(path, false, ink(stroke)),
            Some(hue) => {
                let area = Area::of(&path, false)?;
                samples(area, size, |piece, at| paint(piece, false, ink(hue(at))))?;
            }
        }
    }
    Some(commands)
}

/// Cut only where the stroke lies, at the resolution of a gradient picture or a piece of line.
fn samples(
    area: Area,
    size: [f32; 2],
    mut paint: impl FnMut(Vec<CanvasSegment>, [f32; 2]),
) -> Option<()> {
    let step = size.map(|length| PIECE.max(length / f32::from(gradient::SIDE)));
    let mut pieces = vec![(area, [0.; 2], size)];
    while let Some((area, from, to)) = pieces.pop() {
        if area.is_empty() {
            continue;
        }
        let middle = [f32::midpoint(from[0], to[0]), f32::midpoint(from[1], to[1])];
        let axis = (0..2).find(|&i| to[i] - from[i] > step[i]);
        let Some(i) = axis else {
            paint(area.path(), middle);
            continue;
        };
        let mut end = to;
        let mut start = from;
        end[i] = middle[i];
        start[i] = middle[i];
        let half = Area::of(
            &[
                CanvasSegment::Move(from),
                CanvasSegment::Line([end[0], from[1]]),
                CanvasSegment::Line(end),
                CanvasSegment::Line([from[0], end[1]]),
                CanvasSegment::Close,
            ],
            false,
        )?;
        pieces.push((area.combine(&half, Operation::Intersect), from, end));
        pieces.push((area.combine(&half, Operation::Difference), start, to));
    }
    Some(())
}
