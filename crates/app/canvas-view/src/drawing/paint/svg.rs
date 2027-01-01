//! A node, or the smallest group that has to be put together before anyone sees it, as an SVG in the
//! canvas's own units. The app draws it at the pixels of the box it stands in, so one picture serves
//! every scale.
use std::fmt::Write;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use grida::cg::fe::FeShadow;
use grida::cg::types::{
    BlendMode, GradientStop, ImageFilters, ImageMaskType, ImageRepeat, LayerBlendMode,
    LayerMaskType,
};
use model_wire::picture;
use skia_safe::{Path, PathFillType};

use super::*;
use crate::drawing::{glyphs, short};
use canvas_document::layout::Layout;

/// A combined shape is put together this many times as large as it is, for its bends to be as
/// fine as they are seen close up.
const FINE: f32 = 16.;

/// How far past what is drawn a picture reaches, for the edge to fade out in it.
const MARGIN: f32 = 2.;

/// A picture as it is written, with its photos beside the words: two that are alike are the same
/// picture, and only one that has to be made is put together.
#[derive(PartialEq)]
pub struct Written {
    words: String,
    photos: Vec<Arc<Image>>,
    /// The box it draws.
    pub reach: Reach,
}

impl Written {
    /// The file of what of it is in `shows`.
    pub fn file(&self, shows: Reach) -> Vec<u8> {
        let [left, top, ..] = shows.0;
        let [width, height] = shows.size();
        let head = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="{left} {top} {width} {height}"><defs>"#
        );
        // As long as it gets: one that grows by doubling takes twice the room of a photo it carries.
        let room = { self.photos.iter() }.map(|photo| photo.bytes().len() * 4 / 3 + 256);
        let room = head.len() + self.words.len() + room.sum::<usize>();
        let mut file = String::with_capacity(room);
        file.push_str(&head);
        for (at, photo) in self.photos.iter().enumerate() {
            let Some((format, [wide, high])) = read(photo) else {
                continue;
            };
            let _ = write!(
                file,
                r#"<image id="{}" width="{wide}" height="{high}" preserveAspectRatio="none" href="data:{};base64,"#,
                photo_named(at),
                format.media()
            );
            BASE64_STANDARD.encode_string(photo.bytes(), &mut file);
            file.push_str(r#""/>"#);
        }
        file.push_str(&self.words);
        file.into_bytes()
    }
}

fn photo_named(at: usize) -> String {
    format!("photo{at}")
}

/// What a photo is, and how many pixels wide and high.
pub fn read(photo: &Image) -> Option<(picture::Format, [u32; 2])> {
    let format = picture::format(photo.bytes())?;
    let (wide, high) = picture::dimensions(photo.bytes(), format)?;
    Some((format, [wide, high]))
}

/// `nodes` where they stand, with what each of `cuts` takes off.
pub fn written(
    painter: &Painter<'_>,
    nodes: &[(NodeId, AffineTransform)],
    part: Part,
    cuts: &[Cut],
) -> Option<Written> {
    let mut page = Page {
        painter: Painter {
            scale: FINE,
            ..*painter
        },
        defs: String::new(),
        photos: Vec::new(),
        made: 0,
    };
    let mut piece = match (nodes, part) {
        (nodes, Part::Masked) => page.beside(nodes, 1.),
        ([(id, placed)], part) => page.node(*id, placed, 1., part),
        _ => return None,
    }?;
    for cut in cuts {
        let area = Rectangle {
            x: 0.,
            y: 0.,
            ..cut.area
        };
        let [tl, tr, br, bl] = cut.radii.map(grida::cg::types::Radius::circular);
        let round = RectangularCornerRadius { tl, tr, br, bl };
        let path = path::box_path(area, round, CornerSmoothing::default());
        let at = AffineTransform::new(cut.area.x, cut.area.y, 0.);
        piece = page.cut(piece, &Edge::of(&path, &at)?)?;
    }
    Some(Written {
        words: format!("{}</defs>{}</svg>", page.defs, piece.markup),
        photos: page.photos,
        reach: piece.reach.out(MARGIN),
    })
}

/// Whether what stands in a node is seen through one effect of it, all together.
fn is_surface(node: &Node) -> bool {
    let has = |effects: &LayerEffects| {
        effects.blur.as_ref().is_some_and(|blur| blur.active)
            || effects.shadows.iter().any(FilterShadowEffect::active)
    };
    matches!(node, Node::Container(_)) && node.effects().is_some_and(has)
}

/// The box some markup draws in: its left and top edge, its right and bottom one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach([f32; 4]);

impl From<Rectangle> for Reach {
    fn from(area: Rectangle) -> Self {
        let Rectangle { x, y, .. } = area;
        Reach([x, y, x + area.width, y + area.height])
    }
}

impl Reach {
    /// The box of a node in its own space.
    pub fn of(layout: &Layout, id: NodeId) -> Self {
        let laid = layout.laid.get(&id);
        Reach(laid.map_or([0.; 4], |laid| [0., 0., laid.width, laid.height]))
    }

    fn out(self, by: f32) -> Self {
        let [left, top, right, bottom] = self.0;
        Reach([left - by, top - by, right + by, bottom + by])
    }

    /// A square of `side` round its middle.
    pub fn square(self, side: f32) -> Self {
        let [left, top, right, bottom] = self.0;
        let [x, y] = [left + right, top + bottom].map(|both| (both - side) / 2.);
        Reach([x, y, x + side, y + side])
    }

    /// Whether `other` stands in it, give or take half a point.
    pub fn holds(self, other: Self) -> bool {
        let ([a, b, c, d], [e, f, g, h]) = (self.out(0.5).0, other.0);
        e >= a && f >= b && g <= c && h <= d
    }

    fn or(self, other: Self) -> Self {
        let ([a, b, c, d], [e, f, g, h]) = (self.0, other.0);
        Reach([a.min(e), b.min(f), c.max(g), d.max(h)])
    }

    pub fn and(self, other: Self) -> Option<Self> {
        let ([a, b, c, d], [e, f, g, h]) = (self.0, other.0);
        let both = Reach([a.max(e), b.max(f), c.min(g), d.min(h)]);
        (both.size()[0] > 0. && both.size()[1] > 0.).then_some(both)
    }

    pub fn size(self) -> [f32; 2] {
        [self.0[2] - self.0[0], self.0[3] - self.0[1]]
    }

    pub fn placed(self, placed: &AffineTransform) -> Self {
        let [left, top, right, bottom] = self.0;
        let corners = [[left, top], [right, top], [right, bottom], [left, bottom]]
            .map(|corner| gradient::put(placed, corner));
        let edge = |axis: usize, pick: fn(f32, f32) -> f32| {
            corners
                .iter()
                .map(|corner| corner[axis])
                .reduce(pick)
                .unwrap_or(0.)
        };
        Reach([
            edge(0, f32::min),
            edge(1, f32::min),
            edge(0, f32::max),
            edge(1, f32::max),
        ])
    }

    pub fn area(self) -> Rectangle {
        let [width, height] = self.size();
        Rectangle {
            x: self.0[0],
            y: self.0[1],
            width,
            height,
        }
    }

    /// The same in an element's own words.
    fn said(self) -> String {
        let [width, height] = self.size();
        let [x, y] = [self.0[0], self.0[1]];
        as_is!(
            r#"x="{}" y="{}" width="{}" height="{}""#,
            short(x),
            short(y),
            short(width),
            short(height)
        )
    }
}

/// Markup, and where it draws.
struct Piece {
    markup: String,
    reach: Reach,
}

impl Piece {
    fn over(under: Option<Self>, top: Option<Self>) -> Option<Self> {
        match (under, top) {
            (Some(under), Some(top)) => Some(Piece {
                markup: under.markup + &top.markup,
                reach: under.reach.or(top.reach),
            }),
            (under, top) => under.or(top),
        }
    }

    fn within(self, element: &str) -> Self {
        Piece {
            markup: format!("<g {element}>{}</g>", self.markup),
            ..self
        }
    }
}

/// The boundary of a shape.
struct Edge {
    steps: String,
    even_odd: bool,
    is_closed: bool,
    reach: Reach,
}

impl Edge {
    fn of(path: &Path, placed: &AffineTransform) -> Option<Self> {
        let outline = outline::of(path, placed, 1.)?;
        let [left, top] = outline.from;
        let [right, bottom] = outline.to;
        Some(Edge {
            steps: steps(&outline.segments),
            even_odd: path.fill_type() == PathFillType::EvenOdd,
            is_closed: path.is_last_contour_closed(),
            reach: Reach([left, top, right, bottom]),
        })
    }

    /// A line by itself.
    fn along(path: &[CanvasSegment]) -> Self {
        let ends = path.iter().filter_map(|segment| {
            Some(match segment {
                CanvasSegment::Move(end) | CanvasSegment::Line(end) => [*end; 3],
                CanvasSegment::Quadratic { control, end } => [*control, *end, *end],
                CanvasSegment::Bezier { a, b, end } => [*a, *b, *end],
                CanvasSegment::Circle { center, radius } => {
                    [-1., 0., 1.].map(|way| center.map(|middle| middle + way * radius))
                }
                _ => return None,
            })
        });
        let none = Reach([
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ]);
        Edge {
            steps: steps(path),
            even_odd: false,
            is_closed: false,
            reach: (ends.flatten()).fold(none, |reach, [x, y]| reach.or(Reach([x, y, x, y]))),
        }
    }

    fn element(&self, more: &str) -> String {
        let rule = if self.even_odd {
            r#" fill-rule="evenodd""#
        } else {
            ""
        };
        format!(r#"<path d="{}"{rule} {more}/>"#, self.steps)
    }
}

fn steps(segments: &[CanvasSegment]) -> String {
    let mut steps = String::new();
    let mut put = |step: char, points: &[[f32; 2]]| {
        steps.push(step);
        for [x, y] in points {
            let _ = write!(steps, "{} {} ", short(*x), short(*y));
        }
    };
    for segment in segments {
        match segment {
            CanvasSegment::Move(to) => put('M', &[*to]),
            CanvasSegment::Line(to) => put('L', &[*to]),
            CanvasSegment::Quadratic { control, end } => put('Q', &[*control, *end]),
            CanvasSegment::Bezier { a, b, end } => put('C', &[*a, *b, *end]),
            CanvasSegment::Circle { center, radius } => {
                // How far the handles of a quarter of a circle reach.
                let by = radius * 0.5523;
                let at = |x: f32, y: f32| [center[0] + x, center[1] + y];
                put('M', &[at(*radius, 0.)]);
                let quarters = [[1., 0.], [0., 1.], [-1., 0.], [0., -1.]];
                for [x, y] in quarters {
                    let from = [x * radius, y * radius];
                    let to = [-from[1], from[0]];
                    let a = at(from[0] - y * by, from[1] + x * by);
                    let b = at(to[0] + x * by, to[1] + y * by);
                    put('C', &[a, b, at(to[0], to[1])]);
                }
                put('Z', &[]);
            }
            CanvasSegment::Close => put('Z', &[]),
            _ => {}
        }
    }
    steps
}

/// A paint as SVG has it.
enum Ink {
    /// What a `fill` or a `stroke` names, and how much of it is seen.
    Hue(String, f32),
    /// What covers the shape and is cut to it.
    Cover(String),
}

/// The line round a shape.
struct Round<'a> {
    paints: &'a Paints,
    width: f32,
    align: StrokeAlign,
    words: String,
}

impl Round<'_> {
    /// How far the line reaches past the shape.
    fn out(&self, is_closed: bool) -> f32 {
        match self.align {
            StrokeAlign::Inside if is_closed => 0.,
            StrokeAlign::Outside if is_closed => self.width,
            _ => self.width / 2.,
        }
    }
}

fn matrix(of: &AffineTransform) -> String {
    let [[a, c, e], [b, d, f]] = of.matrix;
    format!("matrix({a} {b} {c} {d} {e} {f})")
}

fn hue(color: CGColor) -> (String, f32) {
    let CGColor { r, g, b, a } = color;
    (format!("#{r:02x}{g:02x}{b:02x}"), f32::from(a) / 255.)
}

fn mode(mode: BlendMode) -> Option<&'static str> {
    Some(match mode {
        BlendMode::Multiply => "multiply",
        BlendMode::Screen => "screen",
        BlendMode::Overlay => "overlay",
        BlendMode::Darken => "darken",
        BlendMode::Lighten => "lighten",
        BlendMode::ColorDodge => "color-dodge",
        BlendMode::ColorBurn => "color-burn",
        BlendMode::HardLight => "hard-light",
        BlendMode::SoftLight => "soft-light",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::Hue => "hue",
        BlendMode::Saturation => "saturation",
        BlendMode::Color => "color",
        BlendMode::Luminosity => "luminosity",
        _ => return None,
    })
}

fn mixed(how: BlendMode) -> String {
    mode(how).map_or_else(String::new, |mode| {
        format!(r#" style="mix-blend-mode:{mode}""#)
    })
}

struct Page<'a> {
    painter: Painter<'a>,
    defs: String,
    photos: Vec<Arc<Image>>,
    made: usize,
}

impl Page<'_> {
    /// Writes down something others name, and answers its name.
    fn define(&mut self, write: impl FnOnce(&str) -> String) -> String {
        self.made += 1;
        let name = format!("n{}", self.made);
        self.defs.push_str(&write(&name));
        name
    }

    fn stops(stops: &[GradientStop]) -> String {
        let stop = |stop: &GradientStop| {
            let (color, seen) = hue(stop.color.to_rgba8());
            format!(
                r#"<stop offset="{}" stop-color="{color}" stop-opacity="{seen}"/>"#,
                stop.offset
            )
        };
        stops.iter().map(stop).collect()
    }

    /// `paint` as it is spread over `area`, for a shape that reaches as far as `over`.
    fn ink(&mut self, paint: &Paint, area: Rectangle, over: Reach) -> Option<Ink> {
        let spread = |transform: &AffineTransform| {
            let [[a, c, e], [b, d, f]] = transform.matrix;
            // What has no height, such as a level line, is painted along its width all the same.
            let long = |side: f32| if side > 0. { side } else { 1. };
            let (wide, high) = (long(area.width), long(area.height));
            let spread = AffineTransform {
                matrix: [
                    [a * wide, c * wide, e * wide + area.x],
                    [b * high, d * high, f * high + area.y],
                ],
            };
            spread.inverse().map(|_| matrix(&spread))
        };
        Some(match paint {
            Paint::Solid(solid) => {
                let (color, seen) = hue(solid.color);
                Ink::Hue(color, seen)
            }
            Paint::LinearGradient(paint) => {
                let spread = spread(&paint.transform)?;
                let unit = |edge: f32| (edge + 1.) / 2.;
                let [x1, y1] = [unit(paint.xy1.x()), unit(paint.xy1.y())];
                let [x2, y2] = [unit(paint.xy2.x()), unit(paint.xy2.y())];
                let stops = Self::stops(&paint.stops);
                let name = self.define(|name| {
                    format!(
                        r#"<linearGradient id="{name}" gradientUnits="userSpaceOnUse" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" gradientTransform="{spread}">{stops}</linearGradient>"#
                    )
                });
                Ink::Hue(format!("url(#{name})"), paint.opacity)
            }
            Paint::RadialGradient(paint) => {
                let spread = spread(&paint.transform)?;
                let stops = Self::stops(&paint.stops);
                let name = self.define(|name| {
                    format!(
                        r#"<radialGradient id="{name}" gradientUnits="userSpaceOnUse" cx="0.5" cy="0.5" r="0.5" gradientTransform="{spread}">{stops}</radialGradient>"#
                    )
                });
                Ink::Hue(format!("url(#{name})"), paint.opacity)
            }
            Paint::SweepGradient(_) | Paint::DiamondGradient(_) => {
                let picture = gradient::picture(paint, area, over.area(), gradient::FINE)?;
                Ink::Cover(format!(
                    r#"<image {} preserveAspectRatio="none" href="data:image/png;base64,{}"/>"#,
                    over.said(),
                    BASE64_STANDARD.encode(picture.bytes())
                ))
            }
            Paint::Image(paint) => return self.photo(paint, area, over),
        })
    }

    fn photo(&mut self, paint: &ImagePaint, area: Rectangle, over: Reach) -> Option<Ink> {
        let photo = self.painter.drawing.pictures.get(&paint.image)?;
        let (_, [wide, high]) = read(&photo)?;
        let sides = [wide as f32, high as f32];
        let placed = placing(paint, sides, area);
        let changes = filters(&paint.filters);
        let filter = match changes.is_empty() {
            true => String::new(),
            false => {
                let name = self.define(|name| {
                    format!(
                        r#"<filter id="{name}" x="0" y="0" width="1" height="1" color-interpolation-filters="sRGB">{changes}</filter>"#
                    )
                });
                format!(r#" filter="url(#{name})""#)
            }
        };
        let known = { self.photos.iter() }.position(|other| Arc::ptr_eq(other, &photo));
        let at = known.unwrap_or_else(|| {
            self.photos.push(photo);
            self.photos.len() - 1
        });
        let image = format!(r##"<use href="#{}"{filter}/>"##, photo_named(at));
        let ImagePaintFit::Tile(tile) = &paint.fit else {
            return Some(Ink::Cover(format!(
                r#"<g transform="{}" opacity="{}">{image}</g>"#,
                matrix(&placed),
                paint.opacity
            )));
        };
        let whole = matches!(tile.repeat, ImageRepeat::Repeat);
        let laid = if whole {
            matrix(&placed)
        } else {
            String::new()
        };
        let name = self.define(|name| {
            format!(
                r#"<pattern id="{name}" patternUnits="userSpaceOnUse" width="{wide}" height="{high}" patternTransform="{laid}">{image}</pattern>"#
            )
        });
        if whole {
            return Some(Ink::Hue(format!("url(#{name})"), paint.opacity));
        }
        let seen = over.placed(&placed.inverse()?).0;
        let row = match tile.repeat {
            ImageRepeat::RepeatX => Reach([seen[0], 0., seen[2], sides[1]]),
            _ => Reach([0., seen[1], sides[0], seen[3]]),
        };
        Some(Ink::Cover(format!(
            r#"<rect {} transform="{}" fill="url(#{name})" opacity="{}"/>"#,
            row.said(),
            matrix(&placed),
            paint.opacity
        )))
    }

    /// The paints over each other, as far as `over`, before they are cut to a shape.
    fn covers(&mut self, paints: &[(&Paint, Ink)], over: Reach) -> String {
        let cover = |(paint, ink): &(&Paint, Ink)| {
            let mixed = mixed(paint.blend_mode());
            match ink {
                Ink::Hue(color, seen) => format!(
                    r#"<rect {} fill="{color}" fill-opacity="{seen}"{mixed}/>"#,
                    over.said()
                ),
                Ink::Cover(markup) if mixed.is_empty() => markup.clone(),
                Ink::Cover(markup) => format!("<g{mixed}>{markup}</g>"),
            }
        };
        paints.iter().map(cover).collect()
    }

    fn inks<'p>(
        &mut self,
        paints: &'p Paints,
        area: Rectangle,
        over: Reach,
    ) -> Vec<(&'p Paint, Ink)> {
        (paints.iter())
            .filter(|paint| paint.visible())
            .filter_map(|paint| Some((paint, self.ink(paint, area, over)?)))
            .collect()
    }

    fn filled(&mut self, edge: &Edge, paints: &Paints, area: Rectangle) -> Option<Piece> {
        let over = edge.reach.out(1.);
        let inks = self.inks(paints, area, over);
        let markup = match inks.as_slice() {
            [] => return None,
            [(_, Ink::Hue(color, seen))] => edge.element(&as_is!(
                r#"fill="{color}" fill-opacity="{seen}""#,
                color = color,
                seen = seen
            )),
            inks => {
                let covers = self.covers(inks, over);
                let rule = if edge.even_odd {
                    r#" clip-rule="evenodd""#
                } else {
                    ""
                };
                let name = self.define(|name| {
                    format!(
                        r#"<clipPath id="{name}"><path d="{}"{rule}/></clipPath>"#,
                        edge.steps
                    )
                });
                format!(r#"<g clip-path="url(#{name})" style="isolation:isolate">{covers}</g>"#)
            }
        };
        Some(Piece {
            markup,
            reach: edge.reach,
        })
    }

    fn lined(&mut self, edge: &Edge, round: &Round<'_>, area: Rectangle) -> Option<Piece> {
        let has_line = round.width > 0. && round.paints.iter().any(Paint::visible);
        if !has_line {
            return None;
        }
        let align = match edge.is_closed {
            true => round.align,
            false => StrokeAlign::Center,
        };
        let (width, out) = match align {
            StrokeAlign::Center => (round.width, round.width / 2.),
            StrokeAlign::Inside => (round.width * 2., 0.),
            StrokeAlign::Outside => (round.width * 2., round.width),
        };
        // A corner that comes to a point reaches further than the line is wide.
        let reach = edge.reach.out(out * 4.);
        let words = as_is!(
            r#"fill="none" stroke-width="{width}" {}"#,
            round.words,
            width = width
        );
        let inks = self.inks(round.paints, area, reach);
        let markup = match inks.as_slice() {
            [] => return None,
            [(_, Ink::Hue(color, seen))] => edge.element(&as_is!(
                r#"{words} stroke="{color}" stroke-opacity="{seen}""#,
                words = words,
                color = color,
                seen = seen
            )),
            inks => {
                let covers = self.covers(inks, reach);
                let line = edge.element(&as_is!(r##"{words} stroke="#fff""##, words = words));
                let name = self.define(|name| {
                    format!(
                        r#"<mask id="{name}" maskUnits="userSpaceOnUse" {}>{line}</mask>"#,
                        reach.said()
                    )
                });
                format!(r#"<g mask="url(#{name})" style="isolation:isolate">{covers}</g>"#)
            }
        };
        let markup = match align {
            StrokeAlign::Center => markup,
            StrokeAlign::Inside => {
                let rule = if edge.even_odd {
                    r#" clip-rule="evenodd""#
                } else {
                    ""
                };
                let name = self.define(|name| {
                    format!(
                        r#"<clipPath id="{name}"><path d="{}"{rule}/></clipPath>"#,
                        edge.steps
                    )
                });
                format!(r#"<g clip-path="url(#{name})">{markup}</g>"#)
            }
            StrokeAlign::Outside => {
                let all = reach.said();
                let hole = edge.element(r##"fill="#000""##);
                let name = self.define(|name| {
                    format!(
                        r##"<mask id="{name}" maskUnits="userSpaceOnUse" {all}><rect {all} fill="#fff"/>{hole}</mask>"##
                    )
                });
                format!(r#"<g mask="url(#{name})">{markup}</g>"#)
            }
        };
        Some(Piece { markup, reach })
    }

    fn filter(&mut self, over: Reach, what: &str) -> String {
        self.define(|name| {
            format!(
                r#"<filter id="{name}" filterUnits="userSpaceOnUse" {} color-interpolation-filters="sRGB">{what}</filter>"#,
                over.said()
            )
        })
    }

    /// The shape of what `input` names, as the shadow has it: wider or narrower, melted and moved.
    fn cast(shadow: &FeShadow, input: &str) -> String {
        let mut cast = String::new();
        let mut input = format!(r#" in="{input}""#);
        if shadow.spread != 0. {
            let operator = if shadow.spread > 0. {
                "dilate"
            } else {
                "erode"
            };
            let radius = shadow.spread.abs();
            let _ = write!(
                cast,
                r#"<feMorphology{input} operator="{operator}" radius="{radius}"/>"#
            );
            input.clear();
        }
        let (color, seen) = hue(shadow.color);
        let _ = write!(
            cast,
            r#"<feGaussianBlur{input} stdDeviation="{}"/><feOffset dx="{}" dy="{}" result="cast"/><feFlood flood-color="{color}" flood-opacity="{seen}"/><feComposite operator="in" in2="cast"/>"#,
            shadow.blur, shadow.dx, shadow.dy
        );
        cast
    }

    fn cast_reach(shadow: &FeShadow, own: Reach) -> Reach {
        let [left, top, right, bottom] = own.out(shadow.blur * 3. + shadow.spread.max(0.)).0;
        Reach([
            left + shadow.dx,
            top + shadow.dy,
            right + shadow.dx,
            bottom + shadow.dy,
        ])
    }

    fn dropped(&mut self, edge: &Edge, shadow: &FeShadow) -> Piece {
        let reach = Self::cast_reach(shadow, edge.reach);
        let name = self.filter(reach.or(edge.reach), &Self::cast(shadow, "SourceAlpha"));
        Piece {
            markup: edge.element(&as_is!(
                r##"fill="#fff" filter="url(#{name})""##,
                name = name
            )),
            reach,
        }
    }

    fn inner(&mut self, edge: &Edge, shadow: &FeShadow) -> Piece {
        let far = shadow.blur * 3. + shadow.spread.abs() + shadow.dx.abs() + shadow.dy.abs();
        let what = format!(
            r#"<feComponentTransfer in="SourceAlpha" result="hole"><feFuncA type="linear" slope="-1" intercept="1"/></feComponentTransfer>{}<feComposite operator="in" in2="SourceAlpha"/>"#,
            Self::cast(shadow, "hole")
        );
        let name = self.filter(edge.reach.out(far), &what);
        Piece {
            markup: edge.element(&as_is!(
                r##"fill="#fff" filter="url(#{name})""##,
                name = name
            )),
            reach: edge.reach,
        }
    }

    fn blurred(&mut self, piece: Piece, radius: f32) -> Piece {
        let reach = piece.reach.out(radius * 3.);
        let name = self.filter(
            reach,
            &format!(r#"<feGaussianBlur stdDeviation="{radius}"/>"#),
        );
        Piece {
            markup: format!(r#"<g filter="url(#{name})">{}</g>"#, piece.markup),
            reach,
        }
    }

    /// A shape with its shadows, its fills and the line round it, in its own space.
    fn shape(
        &mut self,
        edge: &Edge,
        fills: &Paints,
        rounds: &[Piece],
        effects: &LayerEffects,
        area: Rectangle,
    ) -> Option<Piece> {
        let mut all = None;
        let shadows = || effects.shadows.iter().filter(|shadow| shadow.active());
        for shadow in shadows() {
            if let FilterShadowEffect::DropShadow(shadow) = shadow {
                all = Piece::over(all, Some(self.dropped(edge, shadow)));
            }
        }
        all = Piece::over(all, self.filled(edge, fills, area));
        for round in rounds {
            let round = Piece {
                markup: round.markup.clone(),
                reach: round.reach,
            };
            all = Piece::over(all, Some(round));
        }
        for shadow in shadows() {
            if let FilterShadowEffect::InnerShadow(shadow) = shadow {
                all = Piece::over(all, Some(self.inner(edge, shadow)));
            }
        }
        all
    }

    /// The node by itself, in its own space.
    fn own(&mut self, id: NodeId, node: &Node, effects: &LayerEffects) -> Option<Piece> {
        let laid = self.painter.drawing.laid.get(&id);
        let area = Rectangle {
            x: 0.,
            y: 0.,
            width: laid.map_or(0., |laid| laid.width),
            height: laid.map_or(0., |laid| laid.height),
        };
        let here = AffineTransform::identity();
        if Lettering::of(node).is_some() {
            return self.letters(id, node, effects);
        }
        let path = self.painter.shape(id, node)?;
        let edge = Edge::of(&path, &here)?;
        if let Some(line) = line_of(node) {
            // Grida spreads the paints of an outline over a box as large as the outline's own, which
            // begins where the node does; those of a vector's line over the box of that line.
            let spread = |path: &Path, out: f32| {
                let bounds = match node {
                    Node::Vector(_) => path.compute_tight_bounds(),
                    _ => path.bounds(),
                };
                Rectangle {
                    width: bounds.width() + out * 2.,
                    height: bounds.height() + out * 2.,
                    ..area
                }
            };
            let area = spread(&path, 0.);
            let out = match node {
                Node::Vector(_) => round(&line).out(edge.is_closed),
                _ => 0.,
            };
            let lined = spread(&path, out);
            let marked = line.width > 0. && line.markers.iter().any(Mark::has_marker);
            let ends = { outline::of(&path, &here, 1.).filter(|_| marked) }
                .and_then(|whole| outline::marked(&whole.segments, line.markers, line.width));
            let shaft = match path::profile(node, &path) {
                Some(profile) => {
                    let edge = Edge::of(&profile, &here)?;
                    self.filled(&edge, line.strokes, spread(&profile, 0.))
                }
                None => match &ends {
                    Some(ends) => {
                        let shaft = Line {
                            cap: StrokeCap::Butt,
                            dash: line.dash.clone(),
                            ..line
                        };
                        self.lined(&Edge::along(&ends.shaft), &round(&shaft), lined)
                    }
                    None => self.lined(&edge, &round(&line), lined),
                },
            };
            let tips = ends.into_iter().flat_map(|ends| ends.tips);
            let round = tips.fold(shaft, |all, tip| {
                let edge = Edge::along(&tip.path);
                let round = Round {
                    words: String::new(),
                    ..round(&line)
                };
                let tip = match tip.is_open {
                    true => self.lined(&edge, &round, lined),
                    false => self.filled(&edge, line.strokes, lined),
                };
                Piece::over(all, tip)
            });
            let none = Paints::default();
            let fills = line.fills.unwrap_or(&none);
            return self.shape(&edge, fills, round.as_slice(), effects, area);
        }
        with_skin(node, |skin| {
            let round = match skin.width {
                StrokeWidth::Rectangular(_) => {
                    let ring = ring(area, skin);
                    Edge::of(&ring, &here).and_then(|ring| self.filled(&ring, skin.strokes, area))
                }
                _ => self.lined(&edge, &round(&skin.line()), area),
            };
            self.shape(&edge, skin.fills, round.as_slice(), effects, area)
        })?
    }

    fn letters(&mut self, id: NodeId, node: &Node, effects: &LayerEffects) -> Option<Piece> {
        let written = glyphs::written(self.painter.drawing, id, node)?;
        let lines = self.painter.drawing.lines(id)?;
        let set = Lettering::of(node)?;
        let area = Rectangle {
            x: 0.,
            y: 0.,
            width: lines.size.max_width,
            height: set.height.unwrap_or(lines.size.height),
        };
        let (fills, strokes, width, align) = match node {
            Node::TextSpan(rec) => (&rec.fills, &rec.strokes, rec.stroke_width, rec.stroke_align),
            Node::AttributedText(rec) => {
                (&rec.fills, &rec.strokes, rec.stroke_width, rec.stroke_align)
            }
            _ => return None,
        };
        let mut all = None;
        for letters in written {
            let run = letters.run;
            let edge = Edge {
                steps: letters.steps,
                even_odd: false,
                is_closed: true,
                reach: Reach(letters.reach),
            };
            let own = run.and_then(|run| run.fills.clone()).map(Paints::new);
            let fills = own.as_ref().unwrap_or(fills);
            let round = Round {
                paints: run.and_then(|run| run.strokes.as_ref()).unwrap_or(strokes),
                width: run.and_then(|run| run.stroke_width).unwrap_or(width),
                align: run.and_then(|run| run.stroke_align).unwrap_or(align),
                words: as_is!(r#"stroke-linejoin="miter" stroke-miterlimit="4""#).to_owned(),
            };
            // A line that stands on the letters is painted as far as it reaches, one round them as the
            // letters are.
            let lined = match round.align {
                StrokeAlign::Outside => area,
                _ => edge.reach.out(round.out(true)).area(),
            };
            let round = self.lined(&edge, &round, lined);
            let piece = self.shape(&edge, fills, round.as_slice(), effects, area);
            all = Piece::over(all, piece);
            for rule in &letters.rules {
                let own = rule.color.map(|color| {
                    let Rgba { r, g, b, a } = color.into();
                    let [r, g, b, a] = [r, g, b, a].map(|part| (part * 255.).round() as u8);
                    Paints::new([Paint::from(CGColor { r, g, b, a })])
                });
                let dash: Vec<String> = rule.dash.iter().map(f32::to_string).collect();
                let round = Round {
                    paints: own.as_ref().unwrap_or(fills),
                    width: rule.width,
                    align: StrokeAlign::Center,
                    words: format!(r#"stroke-dasharray="{}""#, dash.join(" ")),
                };
                let line = self.lined(&Edge::along(&rule.path), &round, area);
                all = Piece::over(all, line);
            }
        }
        all
    }

    /// A node as it stands in the space it is `placed` in, as faint as all round it make it.
    fn node(
        &mut self,
        id: NodeId,
        placed: &AffineTransform,
        faint: f32,
        part: Part,
    ) -> Option<Piece> {
        let graph = &self.painter.drawing.scene.graph;
        let node = graph.get_node(&id).ok()?;
        if !node.active() || self.painter.hides == Some(id) {
            return None;
        }
        let none = LayerEffects::new();
        let effects = node.effects().unwrap_or(&none);
        let children = match part {
            Part::Own => &[],
            _ => graph.get_children(&id).map_or(&[][..], Vec::as_slice),
        };
        let has_children = !children.is_empty() && !matches!(node, Node::BooleanOperation(_));
        let is_surface = has_children && is_surface(node);
        let opacity = match part {
            Part::Own => 1.,
            _ => opacity(node),
        };
        let faint = faint * opacity;
        let (own_faint, below_faint) = if is_surface { (1., 1.) } else { (faint, faint) };
        let own = match is_surface {
            true => self.own(id, node, &none),
            false => self.own(id, node, effects),
        };
        let seen = |piece: Piece, faint: f32| match faint < 1. {
            true => piece.within(&format!(r#"opacity="{faint}""#)),
            false => piece,
        };
        let mut all = own.map(|own| seen(own, own_faint));
        if has_children {
            let mut below = self.children(children, below_faint);
            if matches!(node, Node::Container(rec) if rec.clip) {
                let edge = self
                    .painter
                    .shape(id, node)
                    .and_then(|path| Edge::of(&path, &AffineTransform::identity()));
                below = below
                    .zip(edge)
                    .and_then(|(below, edge)| self.cut(below, &edge));
            }
            all = Piece::over(all, below);
        }
        let mut all = all?;
        if is_surface {
            for shadow in effects.shadows.iter().rev() {
                if let FilterShadowEffect::DropShadow(shadow) = shadow
                    && shadow.active
                {
                    let reach = Self::cast_reach(shadow, all.reach).or(all.reach);
                    let what = as_is!(
                        r#"{}<feMerge><feMergeNode/><feMergeNode in="SourceGraphic"/></feMerge>"#,
                        Self::cast(shadow, "SourceAlpha")
                    );
                    let name = self.filter(reach, &what);
                    all = Piece {
                        markup: format!(r#"<g filter="url(#{name})">{}</g>"#, all.markup),
                        reach,
                    };
                }
            }
            let path = self.painter.shape(id, node);
            let edge = path.and_then(|path| Edge::of(&path, &AffineTransform::identity()));
            for shadow in &effects.shadows {
                if let FilterShadowEffect::InnerShadow(shadow) = shadow
                    && shadow.active
                    && let Some(edge) = &edge
                {
                    let inner = self.inner(edge, shadow);
                    all = Piece::over(Some(all), Some(inner))?;
                }
            }
        }
        if let Some(radius) = blur(effects).filter(|radius| *radius > 0.) {
            all = self.blurred(all, radius);
        }
        if is_surface {
            all = seen(all, faint);
        }
        let mixed = match node.blend_mode() {
            LayerBlendMode::Blend(mode) => mixed(mode),
            LayerBlendMode::PassThrough => String::new(),
        };
        Some(Piece {
            markup: format!(
                r#"<g transform="{}"{mixed}>{}</g>"#,
                matrix(placed),
                all.markup
            ),
            reach: all.reach.placed(placed),
        })
    }

    /// Nodes that stand beside each other, each that masks over those before it.
    fn children(&mut self, children: &[NodeId], faint: f32) -> Option<Piece> {
        let geometry = &self.painter.drawing.geometry;
        let placed: Vec<(NodeId, AffineTransform)> = children
            .iter()
            .filter_map(|child| Some((*child, geometry.get_transform(child)?)))
            .collect();
        self.beside(&placed, faint)
    }

    fn beside(&mut self, nodes: &[(NodeId, AffineTransform)], faint: f32) -> Option<Piece> {
        let mut all = None;
        let mut run = None;
        for (id, placed) in nodes {
            let node = self.painter.drawing.scene.graph.get_node(id).ok()?;
            let Some(kind) = node.mask().filter(|_| node.active()) else {
                run = Piece::over(run, self.node(*id, placed, faint, Part::Whole));
                continue;
            };
            let Some(behind) = run.take() else {
                continue;
            };
            let masked = match kind {
                LayerMaskType::Geometry => {
                    let edge =
                        (self.painter.shape(*id, node)).and_then(|path| Edge::of(&path, placed));
                    edge.and_then(|edge| self.cut(behind, &edge))
                }
                LayerMaskType::Image(kind) => {
                    let mask = self.node(*id, placed, faint, Part::Whole);
                    mask.and_then(|mask| {
                        let reach = behind.reach.and(mask.reach)?;
                        let kind = match kind {
                            ImageMaskType::Alpha => "alpha",
                            ImageMaskType::Luminance => "luminance",
                        };
                        let name = self.define(|name| {
                            format!(
                                r#"<mask id="{name}" maskUnits="userSpaceOnUse" {} style="mask-type:{kind}">{}</mask>"#,
                                reach.said(),
                                mask.markup
                            )
                        });
                        let markup =
                            format!(r#"<g mask="url(#{name})">{}</g>"#, behind.markup);
                        Some(Piece { markup, reach })
                    })
                }
            };
            all = Piece::over(all, masked);
        }
        Piece::over(all, run)
    }

    fn cut(&mut self, piece: Piece, edge: &Edge) -> Option<Piece> {
        let reach = piece.reach.and(edge.reach)?;
        let rule = if edge.even_odd {
            r#" clip-rule="evenodd""#
        } else {
            ""
        };
        let name = self.define(|name| {
            format!(
                r#"<clipPath id="{name}"><path d="{}"{rule}/></clipPath>"#,
                edge.steps
            )
        });
        Some(Piece {
            markup: format!(r#"<g clip-path="url(#{name})">{}</g>"#, piece.markup),
            reach,
        })
    }
}

fn opacity(node: &Node) -> f32 {
    match node {
        Node::Container(rec) => rec.opacity,
        Node::Tray(rec) => rec.opacity,
        Node::Group(rec) => rec.opacity,
        Node::Rectangle(rec) => rec.opacity,
        Node::Image(rec) => rec.opacity,
        _ => match (line_of(node), Lettering::of(node)) {
            (Some(line), _) => line.opacity,
            (_, Some(set)) => set.opacity,
            _ => 1.,
        },
    }
}

fn round<'a>(line: &Line<'a>) -> Round<'a> {
    let cap = match line.cap {
        StrokeCap::Butt => "butt",
        StrokeCap::Round => "round",
        StrokeCap::Square => "square",
    };
    let join = match line.join {
        StrokeJoin::Miter => "miter",
        StrokeJoin::Round => "round",
        StrokeJoin::Bevel => "bevel",
    };
    let mut words = as_is!(
        r#"stroke-linecap="{cap}" stroke-linejoin="{join}" stroke-miterlimit="{}""#,
        line.miter.max(1.),
        cap = cap,
        join = join
    );
    if !line.dash.is_empty() {
        let dash: Vec<String> = line.dash.iter().map(f32::to_string).collect();
        let _ = write!(words, r#" stroke-dasharray="{}""#, dash.join(" "));
    }
    Round {
        paints: line.strokes,
        width: line.width,
        align: line.align,
        words,
    }
}

/// The line round a box whose sides are each as wide as they say.
fn ring(area: Rectangle, skin: &Skin<'_>) -> Path {
    let out = skin.outside();
    let [top, right, bottom, left] = skin.sides();
    let grown = |by: f32| {
        let [top, right, bottom, left] = [top * by, right * by, bottom * by, left * by];
        let side = |radius: f32, by: f32| {
            if radius > 0. {
                (radius + by).max(0.)
            } else {
                0.
            }
        };
        let mut radius = skin.radius;
        for (corner, across, down) in [
            (&mut radius.tl, left, top),
            (&mut radius.tr, right, top),
            (&mut radius.br, right, bottom),
            (&mut radius.bl, left, bottom),
        ] {
            corner.rx = side(corner.rx, across);
            corner.ry = side(corner.ry, down);
        }
        let size = Rectangle {
            x: 0.,
            y: 0.,
            width: (area.width + left + right).max(0.),
            height: (area.height + top + bottom).max(0.),
        };
        let path = path::box_path(size, radius, skin.smoothing);
        (path, [-left, -top])
    };
    let mut ring = Path::new();
    for (path, [x, y]) in [grown(out), grown(out - 1.)] {
        let at = AffineTransform::new(x, y, 0.);
        let segments = outline::of(&path, &at, 1.).map(|outline| outline.segments);
        for segment in segments.into_iter().flatten() {
            let pair = |[x, y]: [f32; 2]| (x, y);
            match segment {
                CanvasSegment::Move(to) => ring.move_to(pair(to)),
                CanvasSegment::Line(to) => ring.line_to(pair(to)),
                CanvasSegment::Quadratic { control, end } => ring.quad_to(pair(control), pair(end)),
                CanvasSegment::Bezier { a, b, end } => ring.cubic_to(pair(a), pair(b), pair(end)),
                CanvasSegment::Close => ring.close(),
                _ => &mut ring,
            };
        }
    }
    ring.set_fill_type(PathFillType::EvenOdd);
    ring
}

/// Where a picture of `sides` pixels stands over `area`, from its pixels.
fn placing(paint: &ImagePaint, sides: [f32; 2], area: Rectangle) -> AffineTransform {
    let size = [area.width, area.height];
    let turns = paint.quarter_turns % 4;
    let [wide, high] = sides;
    let upright = match turns % 2 {
        1 => [high, wide],
        _ => sides,
    };
    let fills = [size[0] / upright[0], size[1] / upright[1]];
    let scale = match &paint.fit {
        ImagePaintFit::Fit(BoxFit::Fill) => fills,
        ImagePaintFit::Fit(BoxFit::Contain) => [fills[0].min(fills[1]); 2],
        ImagePaintFit::Fit(BoxFit::None) => [1.; 2],
        ImagePaintFit::Fit(_) => [fills[0].max(fills[1]); 2],
        ImagePaintFit::Tile(tile) if tile.scale.is_finite() && tile.scale > 0. => [tile.scale; 2],
        ImagePaintFit::Tile(_) => [1.; 2],
        ImagePaintFit::Transform(_) => fills,
    };
    let placed = match &paint.fit {
        ImagePaintFit::Transform(own) => {
            let [[a, c, e], [b, d, f]] = own.matrix;
            [
                [a * scale[0], c * scale[1], e * size[0]],
                [b * scale[0], d * scale[1], f * size[1]],
            ]
        }
        _ => {
            let left = (size[0] - upright[0] * scale[0]) * (paint.alignement.x() + 1.) / 2.;
            let top = (size[1] - upright[1] * scale[1]) * (paint.alignement.y() + 1.) / 2.;
            [[scale[0], 0., left], [0., scale[1], top]]
        }
    };
    let turned = match turns {
        0 => [[1., 0., 0.], [0., 1., 0.]],
        1 => [[0., -1., high], [1., 0., 0.]],
        2 => [[-1., 0., wide], [0., -1., high]],
        _ => [[0., 1., 0.], [-1., 0., wide]],
    };
    let mut placed = AffineTransform { matrix: placed };
    placed.matrix[0][2] += area.x;
    placed.matrix[1][2] += area.y;
    placed.compose(&AffineTransform { matrix: turned })
}

/// What changes the colours of a picture, in the order Grida does.
fn filters(filters: &ImageFilters) -> String {
    let mut all = String::new();
    let mut change = |rows: [[f32; 4]; 3]| {
        let _ = write!(all, r#"<feColorMatrix type="matrix" values=""#);
        for [red, green, blue, add] in rows {
            let _ = write!(all, "{red} {green} {blue} 0 {add} ");
        }
        all.push_str(r#"0 0 0 1 0"/>"#);
    };
    let each = |[red, green, blue]: [f32; 3], add: f32| {
        [
            [red, 0., 0., add],
            [0., green, 0., add],
            [0., 0., blue, add],
        ]
    };
    let strength = |by: f32| match by <= 0. {
        true => 0.25 + 0.75 * (by + 1.),
        false => 1. + 3. * by,
    };
    if filters.exposure != 0. {
        change(each([strength(filters.exposure); 3], 0.));
    }
    if filters.contrast != 0. {
        let by = strength(filters.contrast);
        change(each([by; 3], 0.5 * (1. - by)));
    }
    if filters.saturation != 0. {
        let by = 1. + filters.saturation;
        let grey = [0.2126, 0.7152, 0.0722].map(|part| part * (1. - by));
        let [red, green, blue] = grey;
        change([
            [red + by, green, blue, 0.],
            [red, green + by, blue, 0.],
            [red, green, blue + by, 0.],
        ]);
    }
    if filters.temperature != 0. {
        let by = 0.4 * filters.temperature;
        change(each([1. + by, 1., 1. - by], 0.));
    }
    if filters.tint != 0. {
        change(each([1., 1. + 0.4 * filters.tint, 1.], 0.));
    }
    all
}
