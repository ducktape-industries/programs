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
use skia_safe::{Path, PathFillType, RRect, Rect};

use super::under::{Beneath, Under, Within, drawn_in, hidden, spread};
use super::*;
use crate::drawing::glyphs::{self, Stretch};
use crate::drawing::short;
use canvas_document::layout::Layout;

mod effect;
mod layer;

use effect::{Filter, Grain};
pub use effect::{SPREAD, bends, cast_far, spreads};
use layer::{Near, Piece, Seen};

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
    /// What is made for what is seen of it alone.
    filters: Vec<Filter>,
    grains: Vec<Grain>,
    nears: Vec<Near>,
    /// How far off a part of it may be shown once more.
    beyond: f32,
    /// The box it draws in, with room for what its effects look at.
    pub reach: Reach,
    /// What of it stands over the picture.
    pub rest: Vec<Rest>,
}

/// Letters of a text that no face of the app has, by the run of it they are of.
#[derive(PartialEq)]
pub struct Rest {
    pub run: Option<usize>,
    pub letters: Stretch,
}

impl Written {
    fn seen(&self, shows: Reach) -> Seen {
        Seen {
            shows,
            beyond: self.beyond,
            most: f32::INFINITY,
        }
    }

    /// How long each side of a picture of it has to be for none of its layers to be cut: the app cuts
    /// one three sides of the picture from where the layer round it begins, and both may go past the
    /// picture.
    fn least(&self, seen: &Seen) -> f32 {
        let filters = self.filters.iter().map(|filter| filter.past(seen));
        let nears = self.nears.iter().map(|near| near.past(seen));
        let [most, next] = filters.chain(nears).fold([0_f32; 2], |[most, next], past| {
            [most.max(past), next.max(past.min(most))]
        });
        (most + next) / 2.
    }

    /// `shows`, with as much round it as a picture of it needs, and no side longer than `most` for
    /// that.
    pub fn roomy(&self, shows: Reach, most: f32) -> Reach {
        let least = (self.least(&self.seen(shows)) + MARGIN).min(most);
        shows.longer(shows.size().map(|side| (least - side).max(0.) / 2.))
    }

    /// The file of what of it is in `shows`, for a unit that is `scale` pixels on the screen.
    pub fn file(&self, shows: Reach, scale: f32) -> Vec<u8> {
        let mut seen = self.seen(shows);
        let side = shows.size()[0].min(shows.size()[1]);
        if self.least(&seen) > side {
            // There is no room for more, and it is better missing on all sides than on two.
            seen.most = side;
        }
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
        for filter in &self.filters {
            filter.write(&seen, &mut file);
        }
        for grain in &self.grains {
            grain.write(shows, scale, &mut file);
        }
        layer::put_near(&self.words, &self.nears, &seen, &mut file);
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

/// `nodes` where they stand, with what each of `cuts` takes off, and as they look on what is under
/// them, and whether what the frame itself lies on was asked for that.
pub fn written(
    painter: &Painter<'_>,
    nodes: &[(NodeId, AffineTransform)],
    part: Part,
    cuts: &[Cut],
) -> (Option<Written>, bool) {
    let mut page = Page {
        painter: Painter {
            scale: FINE,
            ..*painter
        },
        defs: String::new(),
        photos: Vec::new(),
        filters: Vec::new(),
        grains: Vec::new(),
        nears: Vec::new(),
        made: 0,
        space: AffineTransform::identity(),
        around: 0.,
        beyond: 0.,
        needs: None,
        rest: Vec::new(),
        lies_on: false,
    };
    let piece = page.whole(nodes, part, cuts);
    let lies_on = page.lies_on;
    let written = piece.map(|piece| {
        let reach = piece.reach().out(MARGIN);
        let markup = page.laid(piece);
        let mut written = Written {
            words: format!("{}</defs>{markup}</svg>", page.defs),
            photos: page.photos,
            filters: page.filters,
            grains: page.grains,
            nears: page.nears,
            beyond: page.beyond,
            reach,
            rest: page.rest,
        };
        written.reach = written.roomy(reach, f32::INFINITY);
        written
    });
    (written, lies_on)
}

/// Whether what stands in a node is seen through one effect of it, all together.
pub fn is_surface(node: &Node) -> bool {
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
    /// What holds nothing, to which others are added.
    const NONE: Self = Reach([
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ]);

    /// The same, moved by `by`.
    pub fn moved(self, [x, y]: [f32; 2]) -> Self {
        let [left, top, right, bottom] = self.0;
        Reach([left + x, top + y, right + x, bottom + y])
    }

    /// How far it goes past `other` where it goes furthest.
    pub fn past(self, other: Self) -> f32 {
        let ([a, b, c, d], [e, f, g, h]) = (self.0, other.0);
        (e - a).max(f - b).max(c - g).max(d - h).max(0.)
    }

    /// The box of a node in its own space.
    pub fn of(layout: &Layout, id: NodeId) -> Self {
        let laid = layout.laid.get(&id);
        Reach(laid.map_or([0.; 4], |laid| [0., 0., laid.width, laid.height]))
    }

    pub fn out(self, by: f32) -> Self {
        self.longer([by; 2])
    }

    /// The same, going so much further to the left and the right, and up and down.
    pub fn longer(self, [x, y]: [f32; 2]) -> Self {
        let [left, top, right, bottom] = self.0;
        Reach([left - x, top - y, right + x, bottom + y])
    }

    /// A square of `side` round its middle.
    pub fn square(self, side: f32) -> Self {
        let [left, top, right, bottom] = self.0;
        let [x, y] = [left + right, top + bottom].map(|both| (both - side) / 2.);
        Reach([x, y, x + side, y + side])
    }

    /// Whether `other` stands in it, give or take `by`.
    pub fn holds(self, other: Self, by: f32) -> bool {
        let ([a, b, c, d], [e, f, g, h]) = (self.out(by).0, other.0);
        e >= a && f >= b && g <= c && h <= d
    }

    pub fn or(self, other: Self) -> Self {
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

/// The boundary of a shape.
struct Edge {
    steps: String,
    /// Letters that are part of it, as the app is to set them.
    words: String,
    even_odd: bool,
    is_closed: bool,
    reach: Reach,
    /// The box it is, where it is one.
    is_box: Option<RRect>,
}

impl Edge {
    fn of(path: &Path, placed: &AffineTransform) -> Option<Self> {
        let outline = outline::of(path, placed, 1.)?;
        let [left, top] = outline.from;
        let [right, bottom] = outline.to;
        Some(Edge {
            steps: steps(&outline.segments),
            words: String::new(),
            even_odd: path.fill_type() == PathFillType::EvenOdd,
            is_closed: path.is_last_contour_closed(),
            reach: Reach([left, top, right, bottom]),
            is_box: None,
        })
    }

    /// The same box as much larger on every side, or smaller where `by` is less than nothing, its
    /// corners as round as they were: what a square as wide each way covers that goes round the edge,
    /// which is how Grida spreads a shadow. That is no box where its corners would no longer fit.
    fn grown(&self, by: f32) -> Option<Self> {
        let round = self.is_box?;
        let Rect {
            left,
            top,
            right,
            bottom,
        } = *round.rect();
        let size = Rect::new(left - by, top - by, right + by, bottom + by);
        let grown = RRect::new_rect_radii(size, round.radii());
        if size.is_empty() || grown.radii() != round.radii() {
            return None;
        }
        let edge = Self::of(&Path::rrect(grown, None), &AffineTransform::identity())?;
        Some(Self {
            is_box: Some(grown),
            ..edge
        })
    }

    /// Letters as one shape.
    fn lettered(all: &[glyphs::Written<'_>]) -> Self {
        let mut edge = Edge {
            steps: String::new(),
            words: String::new(),
            even_odd: false,
            is_closed: true,
            reach: Reach::NONE,
            is_box: None,
        };
        for letters in all {
            edge.steps.push_str(&letters.steps);
            edge.words.push_str(&letters.markup());
            edge.reach = edge.reach.or(Reach(letters.reach));
        }
        edge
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
        Edge {
            steps: steps(path),
            words: String::new(),
            even_odd: false,
            is_closed: false,
            reach: (ends.flatten())
                .fold(Reach::NONE, |reach, [x, y]| reach.or(Reach([x, y, x, y]))),
            is_box: None,
        }
    }

    fn element(&self, more: &str) -> String {
        let rule = if self.even_odd {
            r#" fill-rule="evenodd""#
        } else {
            ""
        };
        match self.words.is_empty() {
            true => format!(r#"<path d="{}"{rule} {more}/>"#, self.steps),
            false => format!("<g {more}>{}</g>", self.shapes("")),
        }
    }

    /// Each shape it is made of, which are not to stand in a group where they cut something.
    fn shapes(&self, more: &str) -> String {
        let Edge { steps, words, .. } = self;
        match steps.is_empty() {
            true => words.clone(),
            false => format!(r#"<path d="{steps}"{more}/>{words}"#),
        }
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
    /// What covers the shape and is cut to it, and where that draws.
    Cover(String, Reach),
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

/// How a few paints over each other are mixed into what is under them: as the lowest of them says.
/// Each other is mixed into those below it.
pub fn paint_mix<'p>(paints: impl IntoIterator<Item = &'p Paint>) -> Option<&'static str> {
    let mut paints = paints.into_iter().filter(|paint| paint.visible());
    mode(paints.next()?.blend_mode())
}

fn mixed(how: BlendMode) -> String {
    mode(how).map_or_else(String::new, |mode| {
        format!(r#" style="mix-blend-mode:{mode}""#)
    })
}

/// How a node is mixed into what is under it, where it is not simply over that. Grida mixes a group
/// as the group's own nodes say.
pub fn mix(node: &Node) -> Option<&'static str> {
    match node.blend_mode() {
        LayerBlendMode::Blend(how) if !matches!(node, Node::Group(_)) => mode(how),
        _ => None,
    }
}

struct Page<'a> {
    painter: Painter<'a>,
    defs: String,
    photos: Vec<Arc<Image>>,
    filters: Vec<Filter>,
    grains: Vec<Grain>,
    nears: Vec<Near>,
    made: usize,
    /// The space that is written in, as it stands in the picture.
    space: AffineTransform,
    /// How far what is round that looks past what of it is seen.
    around: f32,
    /// The same of all that shows what is under it.
    beyond: f32,
    /// What of the canvas is asked for, where it is not all.
    needs: Option<Reach>,
    /// What stands over the picture of what is written.
    rest: Vec<Rest>,
    /// Whether what the frame lies on was asked for.
    lies_on: bool,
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
                let markup = format!(
                    r#"<image {} preserveAspectRatio="none" href="data:image/png;base64,{}"/>"#,
                    over.said(),
                    BASE64_STANDARD.encode(picture.bytes())
                );
                Ink::Cover(markup, over)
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
            let markup = format!(r#"<g transform="{}">{image}</g>"#, matrix(&placed));
            let stands = Reach([0., 0., sides[0], sides[1]]).placed(&placed);
            return Some(self.covering(markup, stands, paint.opacity));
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
        let markup = format!(
            r#"<rect {} transform="{}" fill="url(#{name})"/>"#,
            row.said(),
            matrix(&placed)
        );
        Some(self.covering(markup, row.placed(&placed), paint.opacity))
    }

    /// `markup` that draws in `reach` as a cover of which so much is `seen`.
    fn covering(&mut self, markup: String, reach: Reach, seen: f32) -> Ink {
        let markup = match seen >= 1. {
            true => markup,
            false => {
                let near = self.near(Some(reach), reach);
                format!(r#"<g opacity="{seen}"{near}>{markup}</g>"#)
            }
        };
        Ink::Cover(markup, reach)
    }

    /// The paints over each other, as far as `over`, before they are cut to a shape, and where they
    /// draw.
    fn covers(&mut self, paints: Vec<(&Paint, Ink)>, over: Reach) -> (String, Reach) {
        let (mut all, mut whole) = (String::new(), over);
        for (paint, ink) in paints {
            let (markup, reach) = match ink {
                Ink::Hue(color, seen) => {
                    let all = over.said();
                    let markup = format!(r#"<rect {all} fill="{color}" fill-opacity="{seen}"/>"#);
                    (markup, over)
                }
                Ink::Cover(markup, reach) => (markup, reach),
            };
            let mixed = mixed(paint.blend_mode());
            if mixed.is_empty() {
                all.push_str(&markup);
            } else {
                let near = self.near(Some(reach), over);
                let _ = write!(all, "<g{mixed}{near}>{markup}</g>");
            }
            whole = whole.or(reach);
        }
        (all, whole)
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
            _ => {
                let (covers, reach) = self.covers(inks, over);
                let clip = self.clip(edge, Some(reach));
                format!(r#"<g {clip} style="isolation:isolate">{covers}</g>"#)
            }
        };
        let piece = Piece::new(markup, edge.reach);
        Some(self.painted(piece, paints))
    }

    /// What is painted with `paints`, mixed into what is under it as they say.
    fn painted(&mut self, piece: Piece, paints: &Paints) -> Piece {
        match paint_mix(paints.iter()) {
            Some(mode) => self.mixed(piece, mode),
            None => piece,
        }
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
            _ => {
                let (covers, whole) = self.covers(inks, reach);
                let near = self.near(Some(whole), reach);
                let line = edge.element(&as_is!(r##"{words} stroke="#fff""##, words = words));
                let name = self.define(|name| {
                    format!(
                        r#"<mask id="{name}" maskUnits="userSpaceOnUse" {}>{line}</mask>"#,
                        reach.said()
                    )
                });
                format!(r#"<g mask="url(#{name})" style="isolation:isolate"{near}>{covers}</g>"#)
            }
        };
        let markup = match align {
            StrokeAlign::Center => markup,
            StrokeAlign::Inside => {
                let clip = self.clip(edge, Some(reach));
                format!("<g {clip}>{markup}</g>")
            }
            StrokeAlign::Outside => {
                let all = reach.said();
                let hole = edge.element(r##"fill="#000""##);
                let name = self.define(|name| {
                    format!(
                        r##"<mask id="{name}" maskUnits="userSpaceOnUse" {all}><rect {all} fill="#fff"/>{hole}</mask>"##
                    )
                });
                let near = self.near(Some(reach), reach);
                format!(r#"<g mask="url(#{name})"{near}>{markup}</g>"#)
            }
        };
        let piece = Piece::new(markup, reach);
        Some(self.painted(piece, round.paints))
    }

    /// A shape with what lies behind it as it shows that, its shadows, its fills and the line round
    /// it, in its own space. `faint` is how much is seen of the paint, and of nothing else.
    fn shape(
        &mut self,
        edge: &Edge,
        fills: &Paints,
        rounds: Option<Piece>,
        set: &Set<'_>,
        area: Rectangle,
    ) -> Option<Piece> {
        let Set { effects, faint, .. } = *set;
        let mut all = self.shadows(edge, effects);
        if set.radii.is_some() {
            all = Piece::over(all, self.seen_through(edge, set, set.bounds));
        }
        let mut paint = self.filled(edge, fills, area);
        let mut grains = effects
            .noises
            .iter()
            .filter(|grain| grain.active)
            .peekable();
        if set.radii.is_some() && paint.is_some() && grains.peek().is_some() {
            for grain in grains {
                paint = Piece::over(paint, Some(self.grain(edge, grain)));
            }
            if is_opaque(fills) {
                // What is under the paint is not seen, whatever the grain is mixed into.
                paint = paint.map(|paint| self.within(paint, r#"style="isolation:isolate""#));
            }
        }
        // Grida fades each paint by itself where nothing else is asked of the node.
        let is_one = effects.needs_opacity_isolation() || !effects.noises.is_empty();
        let paint = Piece::over(paint, rounds).map(|paint| match is_one {
            true => self.faded(paint, faint),
            false => self.each_faded(paint, faint),
        });
        Piece::over(Piece::over(all, paint), self.inner_shadows(edge, effects))
    }

    /// `piece` as a whole as `faint` as that.
    fn faded(&mut self, piece: Piece, faint: f32) -> Piece {
        match piece.is_plain() || faint >= 1. {
            true => self.each_faded(piece, faint),
            false => {
                let reach = piece.reach();
                let whole = Piece::new(self.laid(piece), reach);
                self.each_faded(whole, faint)
            }
        }
    }

    /// The node by itself, in its own space.
    fn own(
        &mut self,
        id: NodeId,
        node: &Node,
        effects: &LayerEffects,
        faint: f32,
    ) -> Option<Piece> {
        let laid = self.painter.drawing.laid.get(&id);
        let area = Rectangle {
            x: 0.,
            y: 0.,
            width: laid.map_or(0., |laid| laid.width),
            height: laid.map_or(0., |laid| laid.height),
        };
        let here = AffineTransform::identity();
        let Painter {
            drawing, beneath, ..
        } = self.painter;
        let mut open = drawing.pictured.open.iter();
        let mut set = Set {
            effects,
            faint,
            bounds: area,
            radii: None,
            is_edged: beneath.ground.is_none() && open.any(|(other, _)| *other == id),
        };
        if Lettering::of(node).is_some() {
            return self.letters(id, node, &set);
        }
        set.radii = Some([0.; 4]);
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
            set.bounds = edge.reach.area();
            return self.shape(&edge, fills, round, &set, area);
        }
        with_skin(node, |skin| {
            let round = match skin.width {
                StrokeWidth::Rectangular(_) => {
                    let ring = ring(area, skin);
                    Edge::of(&ring, &here).and_then(|ring| self.filled(&ring, skin.strokes, area))
                }
                _ => self.lined(&edge, &round(&skin.line()), area),
            };
            set.radii = Some(corners(&skin.radius));
            let edge = Edge {
                is_box: path::round_box(area, skin),
                ..edge
            };
            self.shape(&edge, skin.fills, round, &set, area)
        })?
    }

    fn letters(&mut self, id: NodeId, node: &Node, looks: &Set<'_>) -> Option<Piece> {
        let mut written = glyphs::written(self.painter.drawing, id, node)?;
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
        let runs = match node {
            Node::AttributedText(rec) => &rec.attributed_string.runs[..],
            _ => &[],
        };
        for letters in &mut written {
            let run = { letters.run }
                .and_then(|run| runs.iter().position(|other| std::ptr::eq(other, run)));
            let rest = std::mem::take(&mut letters.rest).into_iter();
            self.rest.extend(rest.map(|letters| Rest { run, letters }));
        }
        written.retain(|letters| letters.reach[0] <= letters.reach[2]);
        let whole = Edge::lettered(&written);
        let mut all = match written.is_empty() {
            true => return None,
            false => self.seen_through(&whole, looks, whole.reach.area()),
        };
        for letters in written {
            let run = letters.run;
            let edge = Edge::lettered(std::slice::from_ref(&letters));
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
            let piece = self.shape(&edge, fills, round, looks, area);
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
                all = Piece::over(all, line.map(|line| self.faded(line, looks.faint)));
            }
        }
        all
    }

    /// A node as it stands in the space it is `placed` in, as `faint` as all round it make it.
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
        let piece = self.placed(placed, |page| page.in_place(id, node, faint, part));
        Some(piece?.placed(placed))
    }

    /// What `write` writes in the space that is `placed` in this one.
    fn placed<T>(&mut self, placed: &AffineTransform, write: impl FnOnce(&mut Self) -> T) -> T {
        let inner = self.space.compose(placed);
        let space = std::mem::replace(&mut self.space, inner);
        let written = write(self);
        self.space = space;
        written
    }

    /// A node in its own space.
    fn in_place(&mut self, id: NodeId, node: &Node, faint: f32, part: Part) -> Option<Piece> {
        let none = LayerEffects::new();
        let effects = node.effects().unwrap_or(&none);
        let children = match part {
            Part::Own => &[],
            _ => {
                let graph = &self.painter.drawing.scene.graph;
                graph.get_children(&id).map_or(&[][..], Vec::as_slice)
            }
        };
        let has_children = !children.is_empty() && !matches!(node, Node::BooleanOperation(_));
        let seen = faint * opacity(node);
        if !has_children || !is_surface(node) {
            let own = self.own_of(id, node, effects, seen);
            let below = (has_children)
                .then(|| self.children(children, seen))
                .flatten();
            return Piece::over(own, self.boxed(id, node, below));
        }
        // All of it is seen through its effects, and then as faint as it is. Grida has what is in it
        // as faint as what is round it besides.
        let needs = self.needs;
        self.needs = needs.map(|needs| needs.out(spread(node)));
        let blur = effects.blur.as_ref().filter(|blur| blur.active);
        let whole = |page: &mut Self| {
            let mut all = page.casting(effects, |page| {
                let own = page.itself(id, node, effects, faint);
                let below = page.children(children, faint);
                Piece::over(own, page.boxed(id, node, below))
            });
            // Grida has what falls into all of it stand within its box, however round that is.
            let bounds = page.bounds(id);
            let path = path::box_path(
                bounds,
                RectangularCornerRadius::default(),
                CornerSmoothing::default(),
            );
            if let Some(edge) = Edge::of(&path, &AffineTransform::identity()) {
                all = Piece::over(all, page.inner_shadows(&edge, effects));
            }
            all
        };
        let all = match blur {
            Some(blur) => self.melted(&blur.blur, self.bounds(id), whole),
            None => whole(self),
        };
        self.needs = needs;
        let all = all.map(|all| self.faded(all, seen))?;
        Some(match mix(node) {
            Some(mode) => self.mixed(all, mode),
            None => all,
        })
    }

    /// The box of a node in its own space, and of a text the one its lines are set in.
    fn bounds(&self, id: NodeId) -> Rectangle {
        let drawing = self.painter.drawing;
        let lines = drawing.lines(id);
        let node = drawing.scene.graph.get_node(&id).ok();
        let set = lines.zip(node.and_then(Lettering::of));
        set.map_or_else(
            || Reach::of(&drawing.layout, id).area(),
            |(lines, set)| {
                let [left, top] = [0., glyphs::down(&lines, &set)];
                Rectangle {
                    x: left,
                    y: top,
                    width: lines.size.max_width,
                    height: set.height.unwrap_or(lines.size.height),
                }
            },
        )
    }

    /// A node without what stands in it and without the effects that has a part in.
    fn itself(
        &mut self,
        id: NodeId,
        node: &Node,
        effects: &LayerEffects,
        faint: f32,
    ) -> Option<Piece> {
        if !self.is_needed(id) {
            return None;
        }
        let alone = LayerEffects {
            shadows: Vec::new(),
            blur: None,
            ..effects.clone()
        };
        self.own(id, node, &alone, faint)
    }

    /// A node that has its effects for itself, without what stands in it.
    fn own_of(
        &mut self,
        id: NodeId,
        node: &Node,
        effects: &LayerEffects,
        faint: f32,
    ) -> Option<Piece> {
        if !self.is_needed(id) {
            return None;
        }
        let blur = effects.blur.as_ref().filter(|blur| blur.active);
        let own = match blur {
            Some(blur) => self.melted(&blur.blur, self.bounds(id), |page| {
                page.own(id, node, effects, faint)
            }),
            None => self.own(id, node, effects, faint),
        }?;
        Some(match mix(node) {
            Some(mode) => self.mixed(own, mode),
            None => own,
        })
    }

    /// Whether any of a node by itself is asked for.
    fn is_needed(&self, id: NodeId) -> bool {
        self.needs.is_none_or(|needs| {
            let drawn = drawn_in(&self.painter.drawing.layout, id);
            drawn.is_some_and(|drawn| drawn.and(needs).is_some())
        })
    }

    /// What stands in a node, as far as the node lets it out.
    fn boxed(&mut self, id: NodeId, node: &Node, below: Option<Piece>) -> Option<Piece> {
        if !matches!(node, Node::Container(rec) if rec.clip) {
            return below;
        }
        let path = self.painter.shape(id, node);
        let edge = path.and_then(|path| Edge::of(&path, &AffineTransform::identity()));
        below
            .zip(edge)
            .and_then(|(below, edge)| self.cut(below, &edge))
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
                        let reach = behind.reach().and(mask.reach())?;
                        let kind = match kind {
                            ImageMaskType::Alpha => "alpha",
                            ImageMaskType::Luminance => "luminance",
                        };
                        let mask = self.laid(mask);
                        let name = self.define(|name| {
                            format!(
                                r#"<mask id="{name}" maskUnits="userSpaceOnUse" {} style="mask-type:{kind}">{mask}</mask>"#,
                                reach.said()
                            )
                        });
                        let near = self.near(Some(behind.reach()), reach);
                        let behind = self.laid(behind);
                        let markup = format!(r#"<g mask="url(#{name})"{near}>{behind}</g>"#);
                        Some(Piece::new(markup, reach))
                    })
                }
            };
            all = Piece::over(all, masked);
        }
        Piece::over(all, run)
    }

    fn cut(&mut self, piece: Piece, edge: &Edge) -> Option<Piece> {
        let clip = self.clip(edge, Some(piece.reach()));
        piece.cut(&clip, edge.reach)
    }

    /// What cuts an element to a shape, in the element's own words. All in that is `holds`, if it is
    /// known.
    fn clip(&mut self, edge: &Edge, holds: Option<Reach>) -> String {
        let rule = if edge.even_odd {
            r#" clip-rule="evenodd""#
        } else {
            ""
        };
        let shapes = edge.shapes(rule);
        let name = self.define(|name| format!(r#"<clipPath id="{name}">{shapes}</clipPath>"#));
        let near = self.near(holds, edge.reach);
        format!(r#"clip-path="url(#{name})"{near}"#)
    }

    /// All of the picture `nodes` are.
    fn whole(
        &mut self,
        nodes: &[(NodeId, AffineTransform)],
        part: Part,
        cuts: &[Cut],
    ) -> Option<Piece> {
        let faint = self.painter.faint;
        let mut piece = match (nodes, part) {
            (nodes, Part::Masked) => self.beside(nodes, faint),
            ([(id, placed)], part) => self.node(*id, placed, faint, part),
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
            piece = self.cut(piece, &Edge::of(&path, &at)?)?;
        }
        if piece.is_plain() {
            return Some(piece);
        }
        match self.under(nodes.first()?, piece.sees()) {
            Some(under) => Some(self.with_what_is_under(under, piece)),
            // What can't be told would be hidden by a picture with the rest of it.
            None => piece.without_what_is_under(),
        }
    }

    /// What lies under a node that is `placed` in the picture, as far as `reach` of that, and nothing
    /// if some of it can't be told.
    fn under(
        &mut self,
        (id, placed): &(NodeId, AffineTransform),
        reach: Reach,
    ) -> Option<Option<Piece>> {
        let Laid {
            layout, pictures, ..
        } = self.painter.drawing;
        let stands = layout.geometry.get_world_transform(id)?;
        let canvas = placed.compose(&stands.inverse()?);
        let area = reach.placed(&canvas.inverse()?);
        let under = Under::of(layout, *id, area);
        if !under.can_be_told(layout, pictures) {
            return None;
        }
        let beneath = match under.is_open {
            true => self.beneath(&canvas, under.area)?,
            false => None,
        };
        self.needs = Some(under.area);
        let within = self.stood_in(&under.within, &canvas, 1.);
        self.needs = None;
        Some(Piece::over(beneath, within))
    }

    /// What is seen of what a node stands in, the outermost of that first.
    fn stood_in(
        &mut self,
        within: &[Within],
        canvas: &AffineTransform,
        faint: f32,
    ) -> Option<Piece> {
        let (step, inner) = within.split_first()?;
        let Laid { layout, .. } = self.painter.drawing;
        let node = layout.scene.graph.get_node(&step.id).ok()?;
        let stands = canvas.compose(&layout.geometry.get_world_transform(&step.id)?);
        let none = LayerEffects::new();
        let effects = node.effects().unwrap_or(&none);
        let seen = faint * opacity(node);
        let all = layout.scene.graph.get_children(&step.id)?;
        let (own, below) = self.placed(&stands, |page| {
            let own = (step.is_seen)
                .then(|| page.itself(step.id, node, effects, seen))
                .flatten();
            let own = own.map(|own| match mix(node) {
                Some(mode) => page.mixed(own, mode),
                None => own,
            });
            (own, page.children(&all[step.children.clone()], seen))
        });
        let below = below.map(|below| below.placed(&stands));
        let mut below = Piece::over(below, self.stood_in(inner, canvas, seen));
        if matches!(node, Node::Container(rec) if rec.clip) {
            let path = self.painter.shape(step.id, node);
            let edge = path.and_then(|path| Edge::of(&path, &stands));
            below = below
                .zip(edge)
                .and_then(|(below, edge)| self.cut(below, &edge));
        }
        Piece::over(own.map(|own| own.placed(&stands)), below)
    }

    /// What the frame itself lies on.
    fn beneath(&mut self, canvas: &AffineTransform, area: Reach) -> Option<Option<Piece>> {
        self.lies_on = true;
        let Beneath { ground, frames } = self.painter.beneath;
        if !self.painter.beneath.can_be_told(area) {
            return None;
        }
        let cover = hidden(frames, area);
        let frames = &frames[cover.unwrap_or(0)..];
        let ground = ground.filter(|_| cover.is_none()).map(|ground| {
            let (color, seen) = hue(ground);
            let over = area.placed(canvas);
            let markup = format!(
                r#"<rect {} fill="{color}" fill-opacity="{seen}"/>"#,
                over.said()
            );
            Piece::new(markup, over)
        });
        let own = self.painter;
        let mut all = ground;
        for (laid, by) in frames {
            let Laid { layout, .. } = &**laid;
            self.painter = Painter {
                drawing: laid,
                hides: None,
                ..own
            };
            self.needs = Some(area.moved(by.map(|by| -by)));
            let moved = canvas.compose(&AffineTransform::new(by[0], by[1], 0.));
            let stands = layout.geometry.get_world_transform(&layout.frame);
            let piece = stands.and_then(|stands| {
                self.node(layout.frame, &moved.compose(&stands), 1., Part::Whole)
            });
            all = Piece::over(all, piece);
        }
        self.painter = own;
        self.needs = None;
        Some(all)
    }
}

/// What a shape is drawn with past its paint.
struct Set<'a> {
    effects: &'a LayerEffects,
    faint: f32,
    /// The box its effects are told for.
    bounds: Rectangle,
    /// How round its corners are to glass. None for letters, which have neither glass nor grain.
    radii: Option<[f32; 4]>,
    /// Whether what it shows of what is under it goes past the frame, where nothing is.
    is_edged: bool,
}

pub fn opacity(node: &Node) -> f32 {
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
