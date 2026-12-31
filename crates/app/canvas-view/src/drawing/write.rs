//! A node of Grida's model as a file keeps it: the inverse of `read`. An edit is what the node says
//! now beside what the file's own node reads as, so what nobody edited, and what Grida's model has
//! no place for, stays the text it was.
use grida::cg::prelude::{
    CGColor, CGColor32F, FeBlur, FeShadow, FilterShadowEffect, ImagePaintFit, LayerBlendMode,
    LayerMaskType, NoiseEffectColors, Paint, Paints, ResourceRef, SingularStrokeWidth, StrokeWidth,
    TextLetterSpacing, TextLineHeight, TextWordSpacing,
};
use grida::cg::types::{
    Axis, BooleanPathOperation, CrossAxisAlignment, FontOpticalSizing, ImageMaskType, LayoutMode,
    LayoutPositioning, LayoutWrap, MainAxisAlignment, RectangularCornerRadius, StyledTextRun,
    TextAlign, TextAlignVertical, TextStyleRec,
};
use grida::math2::box_fit::BoxFit;
use grida::math2::transform::AffineTransform;
use grida::node::schema::{
    ContainerNodeRec, LayerEffects, LayoutChildStyle, LayoutDimensionStyle, LayoutPositioningBasis,
    Node, StrokeStyle,
};
use grida::vectornetwork::VectorNetwork;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::read;
use crate::document;

type Fields = Map<String, Value>;

/// Where a node stands is one fact in five fields, so they are written together.
const BOX: [&str; 5] = [
    "layout_inset_left",
    "layout_inset_top",
    "layout_target_width",
    "layout_target_height",
    "rotation",
];
const DEFAULT_STYLE: &str = "default_style";
const STYLED_RUNS: &str = "styled_runs";

/// `kept`, or a node no file has yet, as `node` is now. Nothing where Grida's model has it as a
/// kind no file can say.
pub fn over(
    kept: Option<&document::Node>,
    id: &str,
    name: &str,
    node: &Node,
) -> Option<document::Node> {
    let mut fields = kept.map_or_else(|| new(id), document::Node::fields);
    let was = kept.and_then(read::record);
    let size = was.as_ref().and_then(|was| kept_size(was, node, &fields));
    let is = written(node, size)?;
    let was = was.and_then(|was| written(&was, kept_size(&was, &was, &fields)));
    let was = was.unwrap_or_default();
    let differs = |key: &str| was.get(key) != is.get(key);
    let is_moved = BOX.iter().any(|key| differs(key));
    let is_one_style_now = !is.contains_key(DEFAULT_STYLE) && fields.contains_key(STYLED_RUNS);
    let is_same = was.keys().chain(is.keys()).all(|key| !differs(key));
    let is_rewritten = is_one_style_now && !is_same;
    for (key, value) in &is {
        let is_of_the_box = is_moved && BOX.contains(&key.as_str());
        if differs(key) || is_of_the_box || is_rewritten {
            fields.insert(key.clone(), value.clone());
        }
    }
    for key in was.keys().filter(|key| !is.contains_key(*key)) {
        fields.remove(key);
    }
    if is_rewritten {
        fields.remove(DEFAULT_STYLE);
        fields.remove(STYLED_RUNS);
    }
    // Each of these says again what another field says.
    let doubles = [("fill_paints", "fill"), ("stroke_paints", "stroke")];
    for (key, double) in doubles {
        if differs(key) {
            fields.remove(double);
        }
    }
    if is_moved {
        fields.remove("transform");
    }
    let is_named = fields.get("name").and_then(Value::as_str) == Some(name);
    if !is_named {
        fields.insert("name".to_owned(), json!(name));
    }
    document::Node::of(&Value::Object(fields)).ok()
}

fn new(id: &str) -> Fields {
    let mut fields = Fields::new();
    fields.insert("id".to_owned(), json!(id));
    fields.insert("locked".to_owned(), json!(false));
    fields
}

/// The size a file says of a node whose own outline Grida's model sizes it by, while that outline is
/// the one the file has.
fn kept_size(was: &Node, now: &Node, fields: &Fields) -> Option<[f32; 2]> {
    let is_same = match (was, now) {
        (Node::Vector(was), Node::Vector(now)) => is_same_network(&was.network, &now.network),
        (Node::Path(_), Node::Path(_)) => true,
        (Node::BooleanOperation(_), Node::BooleanOperation(_)) => true,
        _ => false,
    };
    let side = |key: &str| {
        let side = fields.get(key).and_then(Value::as_f64);
        side.unwrap_or_default() as f32
    };
    is_same.then(|| [side("layout_target_width"), side("layout_target_height")])
}

fn is_same_network(was: &VectorNetwork, now: &VectorNetwork) -> bool {
    was.vertices == now.vertices
        && was.segments.len() == now.segments.len()
        && (was.segments.iter().zip(&now.segments))
            .all(|(was, now)| (was.a, was.b, was.ta, was.tb) == (now.a, now.b, now.ta, now.tb))
}

/// A number as short as the float that is read from it again.
pub fn number(value: f32) -> Value {
    let is_whole = value.fract() == 0. && value.abs() < 1e9;
    match is_whole {
        true => json!(value as i64),
        false => value
            .to_string()
            .parse::<f64>()
            .map_or(json!(0), |value| json!(value)),
    }
}

/// A place or a turn, which a sum of floats leaves a hair beside what was meant.
fn place(value: f32) -> Value {
    number((value * 1000.).round() / 1000.)
}

fn plain(value: &impl Serialize) -> Value {
    serde_json::to_value(value).unwrap_or_default()
}

pub fn color(color: CGColor) -> Value {
    let part = |part: u8| number(f32::from(part) / 255.);
    json!({
        "r": part(color.r()),
        "g": part(color.g()),
        "b": part(color.b()),
        "a": part(color.a()),
    })
}

fn stop_color(color: CGColor32F) -> Value {
    let [r, g, b, a]: [f32; 4] = color.into();
    let [r, g, b, a] = [r, g, b, a].map(number);
    json!({"r": r, "g": g, "b": b, "a": a})
}

fn matrix(transform: &AffineTransform) -> Value {
    let rows = transform.matrix.iter();
    let rows = rows.map(|row| Value::Array(row.iter().copied().map(number).collect()));
    Value::Array(rows.collect())
}

/// What a node says of itself, by the file's names.
struct Writer {
    fields: Fields,
}

impl Writer {
    fn of(kind: &str) -> Writer {
        let mut writer = Writer {
            fields: Fields::new(),
        };
        writer.put("type", json!(kind));
        writer
    }

    fn put(&mut self, key: &str, value: Value) {
        self.fields.insert(key.to_owned(), value);
    }

    fn put_some(&mut self, key: &str, value: Option<Value>) {
        if let Some(value) = value {
            self.put(key, value);
        }
    }

    fn layer(
        &mut self,
        active: bool,
        opacity: f32,
        blend: LayerBlendMode,
        mask: Option<&LayerMaskType>,
    ) {
        self.put("active", json!(active));
        self.put("opacity", number(opacity));
        let blend = match blend {
            LayerBlendMode::PassThrough => json!("pass-through"),
            LayerBlendMode::Blend(blend) => plain(&blend),
        };
        self.put("blend_mode", blend);
        let mask = mask.map(|mask| match mask {
            LayerMaskType::Geometry => json!("geometry"),
            LayerMaskType::Image(ImageMaskType::Alpha) => json!("alpha"),
            LayerMaskType::Image(ImageMaskType::Luminance) => json!("luminance"),
        });
        self.put_some("mask", mask);
    }

    /// A node placed by a transform stands in the file by its box before it is turned about its
    /// middle.
    fn stands(&mut self, transform: &AffineTransform, size: [Option<f32>; 2]) {
        let [width, height] = size.map(Option::unwrap_or_default);
        let [[a, c, x], [b, d, y]] = transform.matrix;
        let middle = [width / 2., height / 2.];
        let left = a * middle[0] + c * middle[1] + x - middle[0];
        let top = b * middle[0] + d * middle[1] + y - middle[1];
        self.put("layout_inset_left", place(left));
        self.put("layout_inset_top", place(top));
        self.put("rotation", place(transform.rotation().to_degrees()));
        self.sized(size);
    }

    fn sized(&mut self, [width, height]: [Option<f32>; 2]) {
        let side = |side: Option<f32>| side.map_or(json!("auto"), place);
        self.put("layout_target_width", side(width));
        self.put("layout_target_height", side(height));
    }

    #[expect(deprecated, reason = "Grida names the way it does not place nodes yet")]
    fn stands_in_a_layout(&mut self, position: &LayoutPositioningBasis, rotation: f32) {
        match position {
            LayoutPositioningBasis::Cartesian(at) => {
                self.put("layout_inset_left", place(at.x));
                self.put("layout_inset_top", place(at.y));
            }
            LayoutPositioningBasis::Inset(insets) => {
                self.put("layout_inset_left", place(insets.left));
                self.put("layout_inset_top", place(insets.top));
                self.put("layout_inset_right", place(insets.right));
                self.put("layout_inset_bottom", place(insets.bottom));
            }
            LayoutPositioningBasis::Anchored => {}
        }
        self.put("rotation", place(rotation));
    }

    fn dimensions(&mut self, dimensions: &LayoutDimensionStyle) {
        self.sized([
            dimensions.layout_target_width,
            dimensions.layout_target_height,
        ]);
        let bounds = [
            ("layout_min_width", dimensions.layout_min_width),
            ("layout_max_width", dimensions.layout_max_width),
            ("layout_min_height", dimensions.layout_min_height),
            ("layout_max_height", dimensions.layout_max_height),
        ];
        for (key, bound) in bounds {
            self.put_some(key, bound.map(number));
        }
        let ratio = dimensions.layout_target_aspect_ratio;
        let ratio = ratio.map(|(width, height)| json!([number(width), number(height)]));
        self.put_some("layout_target_aspect_ratio", ratio);
    }

    fn child(&mut self, child: Option<&LayoutChildStyle>) {
        let positioning = match child.map(|child| child.layout_positioning) {
            Some(LayoutPositioning::Auto) => json!("relative"),
            Some(LayoutPositioning::Absolute) | None => json!("absolute"),
        };
        self.put("layout_positioning", positioning);
    }

    fn corners(&mut self, corners: &RectangularCornerRadius) {
        let of = [
            ("top_left", corners.tl),
            ("top_right", corners.tr),
            ("bottom_right", corners.br),
            ("bottom_left", corners.bl),
        ];
        for (corner, radius) in of {
            let radius = match radius.rx == radius.ry {
                true => number(radius.rx),
                false => json!([number(radius.rx), number(radius.ry)]),
            };
            self.put(&format!("rectangular_corner_radius_{corner}"), radius);
        }
        self.put("corner_radius", number(corners.tl.rx));
    }

    fn fills(&mut self, fills: &Paints) {
        self.put("fill_paints", paints(fills));
    }

    fn strokes(&mut self, strokes: &Paints) {
        self.put("stroke_paints", paints(strokes));
    }

    fn stroke(&mut self, style: &StrokeStyle) {
        self.put("stroke_align", plain(&style.stroke_align));
        self.put("stroke_cap", plain(&style.stroke_cap));
        self.put("stroke_join", plain(&style.stroke_join));
        self.put("stroke_miter_limit", number(style.stroke_miter_limit.0));
        self.dashes(style.stroke_dash_array.as_ref().map(|dash| dash.as_slice()));
    }

    fn dashes(&mut self, dashes: Option<&[f32]>) {
        let dashes = dashes.map(|dashes| dashes.iter().copied().map(number).collect());
        self.put_some("stroke_dash_array", dashes.map(Value::Array));
    }

    fn sides(&mut self, width: &StrokeWidth) {
        let sides = match width {
            StrokeWidth::None => return self.put("stroke_width", json!(0)),
            StrokeWidth::Uniform(width) => return self.put("stroke_width", number(*width)),
            StrokeWidth::Rectangular(sides) => sides,
        };
        self.put("stroke_width", number(sides.max()));
        let sides = [
            ("top", sides.stroke_top_width),
            ("right", sides.stroke_right_width),
            ("bottom", sides.stroke_bottom_width),
            ("left", sides.stroke_left_width),
        ];
        for (side, width) in sides {
            self.put(&format!("rectangular_stroke_width_{side}"), number(width));
        }
    }

    fn width(&mut self, width: SingularStrokeWidth) {
        self.put("stroke_width", number(width.value_or_zero()));
    }

    fn effects(&mut self, effects: &LayerEffects) {
        let shadows: Vec<Value> = (effects.shadows.iter())
            .map(|shadow| match shadow {
                FilterShadowEffect::DropShadow(shadow) => shadow_of(shadow, false),
                FilterShadowEffect::InnerShadow(shadow) => shadow_of(shadow, true),
            })
            .collect();
        if !shadows.is_empty() {
            self.put("fe_shadows", Value::Array(shadows));
        }
        let blur = effects.blur.as_ref().map(
            |blur| json!({"type": "filter-blur", "blur": blurred(&blur.blur), "active": blur.active}),
        );
        self.put_some("fe_blur", blur);
        let behind = effects.backdrop_blur.as_ref().map(|blur| {
            json!({
                "type": "backdrop-filter-blur",
                "blur": blurred(&blur.blur),
                "active": blur.active,
            })
        });
        self.put_some("fe_backdrop_blur", behind);
        let glass = effects.glass.as_ref().map(|glass| {
            json!({
                "type": "glass",
                "light_intensity": number(glass.light_intensity),
                "light_angle": number(glass.light_angle),
                "refraction": number(glass.refraction),
                "depth": number(glass.depth),
                "dispersion": number(glass.dispersion),
                "radius": number(glass.blur_radius),
                "active": glass.active,
            })
        });
        self.put_some("fe_liquid_glass", glass);
        let noises: Vec<Value> = (effects.noises.iter())
            .map(|noise| {
                let mut said = match &noise.coloring {
                    NoiseEffectColors::Mono { color: tint } => {
                        json!({"mode": "mono", "color": color(*tint)})
                    }
                    NoiseEffectColors::Duo { color1, color2 } => json!({
                        "mode": "duo",
                        "color1": color(*color1),
                        "color2": color(*color2),
                    }),
                    NoiseEffectColors::Multi { opacity } => {
                        json!({"mode": "multi", "opacity": number(*opacity)})
                    }
                };
                said["type"] = json!("noise");
                said["noise_size"] = number(noise.noise_size);
                said["density"] = number(noise.density);
                said["num_octaves"] = json!(noise.num_octaves);
                said["seed"] = number(noise.seed);
                said["active"] = json!(noise.active);
                said["blend_mode"] = plain(&noise.blend_mode);
                said
            })
            .collect();
        if !noises.is_empty() {
            self.put("fe_noises", Value::Array(noises));
        }
    }

    fn text(
        &mut self,
        align: TextAlign,
        align_vertical: TextAlignVertical,
        max_lines: Option<usize>,
    ) {
        self.put("text_align", plain(&align));
        self.put("text_align_vertical", plain(&align_vertical));
        self.put_some("max_lines", max_lines.map(|lines| json!(lines)));
    }
}

fn blurred(blur: &FeBlur) -> Value {
    match blur {
        FeBlur::Gaussian(blur) => json!({"type": "blur", "radius": number(blur.radius)}),
        FeBlur::Progressive(blur) => json!({
            "type": "progressive-blur",
            "x1": number(blur.start.0),
            "y1": number(blur.start.1),
            "x2": number(blur.end.0),
            "y2": number(blur.end.1),
            "radius": number(blur.radius),
            "radius2": number(blur.radius2),
        }),
    }
}

fn shadow_of(shadow: &FeShadow, inset: bool) -> Value {
    json!({
        "type": "shadow",
        "color": color(shadow.color),
        "dx": number(shadow.dx),
        "dy": number(shadow.dy),
        "blur": number(shadow.blur),
        "spread": number(shadow.spread),
        "inset": inset,
        "active": shadow.active,
    })
}

fn paints(paints: &Paints) -> Value {
    Value::Array(paints.iter().map(paint).collect())
}

fn paint(paint: &Paint) -> Value {
    let stops = |stops: &[grida::cg::prelude::GradientStop]| -> Value {
        let stops = stops.iter();
        let stops = stops
            .map(|stop| json!({"offset": number(stop.offset), "color": stop_color(stop.color)}));
        Value::Array(stops.collect())
    };
    match paint {
        Paint::Solid(solid) => json!({
            "type": "solid",
            "color": color(solid.color),
            "blend_mode": plain(&solid.blend_mode),
            "active": solid.active,
        }),
        Paint::LinearGradient(linear) => {
            let point = |x: f32, y: f32| json!([number((x + 1.) / 2.), number((y + 1.) / 2.)]);
            json!({
                "type": "linear_gradient",
                "transform": matrix(&linear.transform),
                "xy1": point(linear.xy1.0, linear.xy1.1),
                "xy2": point(linear.xy2.0, linear.xy2.1),
                "stops": stops(&linear.stops),
                "opacity": number(linear.opacity),
                "blend_mode": plain(&linear.blend_mode),
                "active": linear.active,
            })
        }
        Paint::RadialGradient(radial) => json!({
            "type": "radial_gradient",
            "transform": matrix(&radial.transform),
            "stops": stops(&radial.stops),
            "opacity": number(radial.opacity),
            "blend_mode": plain(&radial.blend_mode),
            "active": radial.active,
        }),
        Paint::DiamondGradient(diamond) => json!({
            "type": "diamond_gradient",
            "transform": matrix(&diamond.transform),
            "stops": stops(&diamond.stops),
            "opacity": number(diamond.opacity),
            "blend_mode": plain(&diamond.blend_mode),
            "active": diamond.active,
        }),
        Paint::SweepGradient(sweep) => json!({
            "type": "sweep_gradient",
            "transform": matrix(&sweep.transform),
            "stops": stops(&sweep.stops),
            "opacity": number(sweep.opacity),
            "blend_mode": plain(&sweep.blend_mode),
            "active": sweep.active,
        }),
        Paint::Image(image) => {
            let (ResourceRef::RID(source) | ResourceRef::HASH(source)) = &image.image;
            let mut said = json!({
                "type": "image",
                "src": source,
                "quarter_turns": image.quarter_turns,
                "scale": 1,
                "repeat": "repeat",
                "opacity": number(image.opacity),
                "blend_mode": plain(&image.blend_mode),
                "filters": plain(&image.filters),
                "active": image.active,
            });
            match &image.fit {
                ImagePaintFit::Fit(fit) => said["fit"] = json!(fit_name(fit)),
                ImagePaintFit::Transform(transform) => {
                    said["fit"] = json!("transform");
                    said["transform"] = matrix(transform);
                }
                ImagePaintFit::Tile(tile) => {
                    said["fit"] = json!("tile");
                    said["scale"] = number(tile.scale);
                    said["repeat"] = plain(&tile.repeat);
                }
            }
            said
        }
    }
}

fn fit_name(fit: &BoxFit) -> &'static str {
    match fit {
        BoxFit::Contain => "contain",
        BoxFit::Cover => "cover",
        BoxFit::Fill => "fill",
        BoxFit::None => "none",
    }
}

fn network(network: &VectorNetwork) -> Value {
    let point = |(x, y): (f32, f32)| json!([number(x), number(y)]);
    let segments = network.segments.iter().map(|segment| {
        json!({
            "a": segment.a,
            "b": segment.b,
            "ta": point(segment.ta),
            "tb": point(segment.tb),
        })
    });
    json!({
        "vertices": network.vertices.iter().copied().map(point).collect::<Vec<_>>(),
        "segments": segments.collect::<Vec<_>>(),
    })
}

/// One part of a text with a style of its own, counted as `read` reads it.
fn part(words: &str, run: &StyledTextRun) -> Value {
    let unit_at = |at: u32| words[..at as usize].encode_utf16().count();
    let mut part = json!({
        "start": unit_at(run.start),
        "end": unit_at(run.end),
        "style": style(&run.style),
    });
    if let Some(fills) = &run.fills {
        part["fill_paints"] = fills.iter().map(paint).collect();
    }
    part
}

fn style(style: &TextStyleRec) -> Fields {
    let mut fields = Writer {
        fields: Fields::new(),
    };
    fields.put("font_family", json!(style.font_family));
    fields.put("font_size", number(style.font_size));
    fields.put("font_weight", json!(style.font_weight.value()));
    fields.put_some("font_width", style.font_width.map(number));
    fields.put("font_style_italic", json!(style.font_style_italic));
    fields.put("font_kerning", json!(style.font_kerning));
    let letters = match style.letter_spacing {
        TextLetterSpacing::Factor(factor) => factor,
        TextLetterSpacing::Fixed(space) => space / style.font_size.max(f32::EPSILON),
    };
    fields.put("letter_spacing", number(letters));
    let words = match style.word_spacing {
        TextWordSpacing::Factor(factor) => Some(factor),
        TextWordSpacing::Fixed(0.) => None,
        TextWordSpacing::Fixed(space) => Some(space / style.font_size.max(f32::EPSILON)),
    };
    if let Some(words) = words {
        fields.put("word_spacing", number(words));
    }
    let line = match style.line_height {
        TextLineHeight::Normal => None,
        TextLineHeight::Factor(factor) => Some(factor),
        TextLineHeight::Fixed(height) => Some(height / style.font_size.max(f32::EPSILON)),
    };
    fields.put_some("line_height", line.map(number));
    let sizing = match style.font_optical_sizing {
        FontOpticalSizing::Auto => None,
        FontOpticalSizing::None => Some(json!("none")),
        FontOpticalSizing::Fixed(size) => Some(number(size)),
    };
    fields.put_some("font_optical_sizing", sizing);
    fields.put("text_transform", plain(&style.text_transform));
    if let Some(features) = &style.font_features {
        let features = features.iter();
        let features = features.map(|feature| (feature.tag.clone(), json!(feature.value)));
        fields.put("font_features", Value::Object(features.collect()));
    }
    if let Some(variations) = &style.font_variations {
        let variations = variations.iter();
        let variations = variations.map(|axis| (axis.axis.clone(), number(axis.value)));
        fields.put("font_variations", Value::Object(variations.collect()));
    }
    if let Some(line) = &style.text_decoration {
        fields.put("text_decoration_line", plain(&line.text_decoration_line));
        fields.put_some(
            "text_decoration_style",
            line.text_decoration_style.as_ref().map(plain),
        );
    }
    fields.fields
}

fn layout(writer: &mut Writer, container: &ContainerNodeRec) {
    let layout = &container.layout_container;
    let mode = match layout.layout_mode {
        LayoutMode::Normal => "flow",
        LayoutMode::Flex => "flex",
    };
    writer.put("layout_mode", json!(mode));
    let direction = match layout.layout_direction {
        Axis::Horizontal => "horizontal",
        Axis::Vertical => "vertical",
    };
    writer.put("layout_direction", json!(direction));
    let wrap = layout.layout_wrap.map(|wrap| match wrap {
        LayoutWrap::Wrap => json!("wrap"),
        LayoutWrap::NoWrap => json!("nowrap"),
    });
    writer.put_some("layout_wrap", wrap);
    let main = layout.layout_main_axis_alignment.map(|align| match align {
        MainAxisAlignment::Start => json!("start"),
        MainAxisAlignment::End => json!("end"),
        MainAxisAlignment::Center => json!("center"),
        MainAxisAlignment::SpaceBetween => json!("space-between"),
        MainAxisAlignment::SpaceAround => json!("space-around"),
        MainAxisAlignment::SpaceEvenly => json!("space-evenly"),
        MainAxisAlignment::Stretch => json!("stretch"),
    });
    writer.put_some("layout_main_axis_alignment", main);
    let cross = layout.layout_cross_axis_alignment.map(|align| match align {
        CrossAxisAlignment::Start => json!("start"),
        CrossAxisAlignment::End => json!("end"),
        CrossAxisAlignment::Center => json!("center"),
        CrossAxisAlignment::Stretch => json!("stretch"),
    });
    writer.put_some("layout_cross_axis_alignment", cross);
    let gap = layout.layout_gap.unwrap_or_default();
    writer.put("layout_main_axis_gap", number(gap.main_axis_gap));
    writer.put("layout_cross_axis_gap", number(gap.cross_axis_gap));
    let padding = layout.layout_padding.unwrap_or_default();
    let sides = [
        ("layout_padding_top", padding.top),
        ("layout_padding_right", padding.right),
        ("layout_padding_bottom", padding.bottom),
        ("layout_padding_left", padding.left),
    ];
    for (key, side) in sides {
        writer.put(key, number(side));
    }
}

fn written(node: &Node, kept_size: Option<[f32; 2]>) -> Option<Fields> {
    let outlined = |size: [f32; 2]| kept_size.unwrap_or(size).map(Some);
    let mut w;
    match node {
        Node::Container(n) => {
            w = Writer::of("container");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            w.stands_in_a_layout(&n.position, n.rotation);
            w.dimensions(&n.layout_dimensions);
            w.child(n.layout_child.as_ref());
            layout(&mut w, n);
            w.corners(&n.corner_radius);
            if !n.corner_smoothing.is_zero() {
                w.put("corner_smoothing", number(n.corner_smoothing.value()));
            }
            w.fills(&n.fills);
            w.strokes(&n.strokes);
            w.stroke(&n.stroke_style);
            w.sides(&n.stroke_width);
            w.effects(&n.effects);
            w.put("clips_content", json!(n.clip));
        }
        Node::Tray(n) => {
            w = Writer::of("tray");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            w.stands_in_a_layout(&n.position, n.rotation);
            w.dimensions(&n.layout_dimensions);
            w.corners(&n.corner_radius);
            w.fills(&n.fills);
            w.strokes(&n.strokes);
            w.stroke(&n.stroke_style);
            w.sides(&n.stroke_width);
        }
        Node::Group(n) => {
            w = Writer::of("group");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            w.stands(&n.transform.unwrap_or_default(), [None, None]);
        }
        Node::Rectangle(n) => {
            w = Writer::of("rectangle");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            w.stands(&n.transform, [n.size.width, n.size.height].map(Some));
            w.child(n.layout_child.as_ref());
            w.corners(&n.corner_radius);
            w.fills(&n.fills);
            w.strokes(&n.strokes);
            w.stroke(&n.stroke_style);
            w.sides(&n.stroke_width);
            w.effects(&n.effects);
        }
        Node::Image(n) => {
            w = Writer::of("image");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            w.stands(&n.transform, [n.size.width, n.size.height].map(Some));
            w.child(n.layout_child.as_ref());
            w.corners(&n.corner_radius);
            w.strokes(&n.strokes);
            w.stroke(&n.stroke_style);
            w.sides(&n.stroke_width);
            w.effects(&n.effects);
            let (ResourceRef::RID(source) | ResourceRef::HASH(source)) = &n.image;
            w.put("src", json!(source));
            if let ImagePaintFit::Fit(fit) = &n.fill.fit {
                w.put("fit", json!(fit_name(fit)));
            }
        }
        Node::Ellipse(n) => {
            w = Writer::of("ellipse");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            w.stands(&n.transform, [n.size.width, n.size.height].map(Some));
            w.child(n.layout_child.as_ref());
            w.fills(&n.fills);
            w.strokes(&n.strokes);
            w.stroke(&n.stroke_style);
            w.width(n.stroke_width.clone());
            w.effects(&n.effects);
            w.put_some("angle", n.angle.map(number));
            w.put("angle_offset", number(n.start_angle));
            w.put_some("inner_radius", n.inner_radius.map(number));
            w.put_some("corner_radius", n.corner_radius.map(number));
        }
        Node::RegularPolygon(n) => {
            w = Writer::of("polygon");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            w.stands(&n.transform, [n.size.width, n.size.height].map(Some));
            w.child(n.layout_child.as_ref());
            w.put("point_count", json!(n.point_count));
            w.put("corner_radius", number(n.corner_radius));
            w.fills(&n.fills);
            w.strokes(&n.strokes);
            w.stroke(&n.stroke_style);
            w.width(n.stroke_width.clone());
            w.effects(&n.effects);
        }
        Node::RegularStarPolygon(n) => {
            w = Writer::of("star");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            w.stands(&n.transform, [n.size.width, n.size.height].map(Some));
            w.child(n.layout_child.as_ref());
            w.put("point_count", json!(n.point_count));
            w.put("inner_radius", number(n.inner_radius));
            w.put("corner_radius", number(n.corner_radius));
            w.fills(&n.fills);
            w.strokes(&n.strokes);
            w.stroke(&n.stroke_style);
            w.width(n.stroke_width.clone());
            w.effects(&n.effects);
        }
        Node::Line(n) => {
            w = Writer::of("line");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            w.stands(&n.transform, [n.size.width, 0.].map(Some));
            w.child(n.layout_child.as_ref());
            w.strokes(&n.strokes);
            w.put("stroke_width", number(n.stroke_width));
            w.put("stroke_cap", plain(&n.stroke_cap));
            w.put("stroke_align", plain(&n._data_stroke_align));
            w.put("stroke_miter_limit", number(n.stroke_miter_limit.0));
            w.dashes(n.stroke_dash_array.as_ref().map(|dash| dash.as_slice()));
            w.put("marker_start_shape", plain(&n.marker_start_shape));
            w.put("marker_end_shape", plain(&n.marker_end_shape));
            w.effects(&n.effects);
        }
        Node::Path(n) => {
            w = Writer::of("path");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            w.stands(&n.transform, outlined([0., 0.]));
            w.child(n.layout_child.as_ref());
            w.put("data", json!(n.data));
            w.fills(&n.fills);
            w.strokes(&n.strokes);
            w.stroke(&n.stroke_style);
            w.width(n.stroke_width.clone());
            w.effects(&n.effects);
        }
        Node::Vector(n) => {
            w = Writer::of("vector");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            let bounds = n.network.bounds();
            w.stands(&n.transform, outlined([bounds.width, bounds.height]));
            w.child(n.layout_child.as_ref());
            w.put("vector_network", network(&n.network));
            w.put("corner_radius", number(n.corner_radius));
            w.fills(&n.fills);
            w.strokes(&n.strokes);
            w.put("stroke_width", number(n.stroke_width));
            w.put("stroke_align", plain(&n.stroke_align));
            w.put("stroke_cap", plain(&n.stroke_cap));
            w.put("stroke_join", plain(&n.stroke_join));
            w.put("stroke_miter_limit", number(n.stroke_miter_limit.0));
            w.dashes(n.stroke_dash_array.as_ref().map(|dash| dash.as_slice()));
            w.put("marker_start_shape", plain(&n.marker_start_shape));
            w.put("marker_end_shape", plain(&n.marker_end_shape));
            let profile = n.stroke_width_profile.as_ref();
            let profile = profile.map(|profile| json!({"stops": plain(&profile.stops)}));
            w.put_some("stroke_width_profile", profile);
            w.effects(&n.effects);
        }
        Node::BooleanOperation(n) => {
            w = Writer::of("boolean");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            w.stands(&n.transform.unwrap_or_default(), outlined([0., 0.]));
            let op = match n.op {
                BooleanPathOperation::Union => "union",
                BooleanPathOperation::Intersection => "intersection",
                BooleanPathOperation::Difference => "difference",
                BooleanPathOperation::Xor => "xor",
            };
            w.put("op", json!(op));
            w.put_some("corner_radius", n.corner_radius.map(number));
            w.fills(&n.fills);
            w.strokes(&n.strokes);
            w.stroke(&n.stroke_style);
            w.width(n.stroke_width.clone());
            w.effects(&n.effects);
        }
        Node::TextSpan(n) => {
            w = Writer::of("tspan");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            w.stands(&n.transform, [n.width, n.height]);
            w.child(n.layout_child.as_ref());
            w.put("text", json!(n.text));
            w.fields.extend(style(&n.text_style));
            w.text(n.text_align, n.text_align_vertical, n.max_lines);
            w.fills(&n.fills);
            w.strokes(&n.strokes);
            w.put("stroke_width", number(n.stroke_width));
            w.put("stroke_align", plain(&n.stroke_align));
            w.effects(&n.effects);
        }
        Node::AttributedText(n) => {
            w = Writer::of("text");
            w.layer(n.active, n.opacity, n.blend_mode, n.mask.as_ref());
            w.stands(&n.transform, [n.width, n.height]);
            w.child(n.layout_child.as_ref());
            let words = &n.attributed_string.text;
            w.put("text", json!(words));
            w.put(DEFAULT_STYLE, Value::Object(style(&n.default_style)));
            let runs = n.attributed_string.runs.iter();
            w.put(STYLED_RUNS, runs.map(|run| part(words, run)).collect());
            w.text(n.text_align, n.text_align_vertical, n.max_lines);
            w.fills(&n.fills);
            w.strokes(&n.strokes);
            w.put("stroke_width", number(n.stroke_width));
            w.put("stroke_align", plain(&n.stroke_align));
            w.effects(&n.effects);
        }
        Node::Polygon(_)
        | Node::InitialContainer(_)
        | Node::Error(_)
        | Node::MarkdownEmbed(_)
        | Node::HTMLEmbed(_) => return None,
    }
    Some(w.fields)
}
