//! What the chosen nodes have that can be set, section by section as Grida has it, told of the
//! first of them; and setting it on all of them through Grida's own bindings, each time as one step
//! an undo takes back.
use grida::cg::prelude::{CGColor, Paint};
use grida_editor::paint_session::gradient::mode as gradient;
use grida_editor::paint_session::gradient::ops;
use grida_editor::ui::bind::{
    self, Binding, BindingPhase, BindingProperty, BindingValue, Emission, ListOp, STROKE_ALIGNS,
    STROKE_CAPS, STROKE_JOINS, TEXT_ALIGN_VERTICALS, TEXT_ALIGNS,
};

pub use grida_editor::ui::bind::BindingValue as Value;

use super::*;

/// What a fact is of: a property, with which paint or shadow it is of, or a part of a gradient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Of {
    Bound(BindingProperty, Option<usize>),
    StopColour(PaintTarget, usize, usize),
    StopPlace(PaintTarget, usize, usize),
}

/// What it is now, as it is shown.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Number(f32),
    /// Of one, shown of a hundred.
    Share(f32),
    Words(String),
    Is(bool),
    /// One of these.
    One(usize, Vec<&'static str>),
    Colour(CGColor),
    /// The picture one of its paints is.
    Picture(PaintTarget, usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub name: &'static str,
    pub of: Of,
    pub shown: Shown,
}

/// What a press beside a fact or a section does to its list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Add(BindingProperty),
    Remove(BindingProperty, usize),
    AddStop(PaintTarget, usize),
    RemoveStop(PaintTarget, usize, usize),
    /// Shapes the gradient on the canvas, or stops shaping it.
    Shape(PaintTarget, usize),
    ClearBackground,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub facts: Vec<Fact>,
    pub removes: Option<Act>,
    /// Whether the gradient is being shaped.
    pub shapes: Option<(Act, bool)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub title: &'static str,
    pub adds: Option<Act>,
    pub lines: Vec<Line>,
}

/// How far a value being set is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    /// Shown, and not kept yet.
    Tried,
    Kept,
}

pub fn weights() -> Vec<&'static str> {
    vec![
        say!(weight_thin),
        say!(weight_light),
        say!(weight_regular),
        say!(weight_medium),
        say!(weight_bold),
    ]
}

pub fn text_aligns() -> Vec<&'static str> {
    vec![
        say!(align_left),
        say!(align_center),
        say!(align_right),
        say!(align_justify),
    ]
}

pub fn text_verticals() -> Vec<&'static str> {
    vec![say!(align_top), say!(align_middle), say!(align_bottom)]
}

pub fn stroke_aligns() -> Vec<&'static str> {
    vec![
        say!(stroke_inside),
        say!(stroke_center),
        say!(stroke_outside),
    ]
}

pub fn stroke_caps() -> Vec<&'static str> {
    vec![say!(cap_butt), say!(cap_round), say!(cap_square)]
}

pub fn stroke_joins() -> Vec<&'static str> {
    vec![say!(join_miter), say!(join_round), say!(join_bevel)]
}

pub fn paint_kinds() -> Vec<&'static str> {
    vec![
        say!(paint_solid),
        say!(paint_linear),
        say!(paint_radial),
        say!(paint_sweep),
        say!(paint_diamond),
    ]
}

pub fn shadow_kinds() -> Vec<&'static str> {
    vec![say!(shadow_drop), say!(shadow_inner)]
}

fn at<T: PartialEq, L>(table: &[(L, T)], value: &T) -> usize {
    let found = table.iter().position(|(_, other)| other == value);
    found.unwrap_or_default()
}

fn bound(name: &'static str, property: BindingProperty, shown: Shown) -> Fact {
    entry(name, property, None, shown)
}

fn entry(
    name: &'static str,
    property: BindingProperty,
    entry: Option<usize>,
    shown: Shown,
) -> Fact {
    let of = Of::Bound(property, entry);
    Fact { name, of, shown }
}

/// The lines of the facts there are, one each.
fn each(facts: impl IntoIterator<Item = Option<Fact>>) -> Vec<Line> {
    let facts = facts.into_iter().flatten();
    facts.map(|fact| together([Some(fact)])).collect()
}

fn together(facts: impl IntoIterator<Item = Option<Fact>>) -> Line {
    Line {
        facts: facts.into_iter().flatten().collect(),
        ..Line::default()
    }
}

/// The colour a paint is told by.
fn swatch(paint: &Paint) -> CGColor {
    match (paint, gradient::stops_of(paint)) {
        (Paint::Solid(solid), _) => solid.color,
        (_, Some([first, ..])) => first.color.to_rgba8(),
        _ => CGColor::from_rgba(0, 0, 0, 255),
    }
}

fn kind_of(paint: &Paint) -> usize {
    match paint {
        Paint::Solid(_) | Paint::Image(_) => 0,
        Paint::LinearGradient(_) => 1,
        Paint::RadialGradient(_) => 2,
        Paint::SweepGradient(_) => 3,
        Paint::DiamondGradient(_) => 4,
    }
}

impl Editing {
    pub fn facts(&self) -> Vec<Section> {
        let Some(first) = self.editor.selection().first() else {
            return vec![self.background()];
        };
        let mut sections = vec![self.layer(first), self.place(first)];
        sections.push(self.lettering(first));
        sections.extend(self.paints(first, PaintTarget::Fill));
        sections.extend(self.paints(first, PaintTarget::Stroke));
        sections.push(self.outline(first));
        sections.extend(self.effects(first));
        sections.retain(|section| section.adds.is_some() || !section.lines.is_empty());
        sections
    }

    fn background(&self) -> Section {
        let colour = self.editor.background_color();
        let white = CGColor::from_rgba(255, 255, 255, 255);
        let shown = Shown::Colour(colour.unwrap_or(white));
        let fact = bound(say!(background), BindingProperty::SceneBackground, shown);
        let line = Line {
            removes: colour.map(|_| Act::ClearBackground),
            ..together([Some(fact)])
        };
        Section {
            title: say!(scene),
            adds: None,
            lines: vec![line],
        }
    }

    fn layer(&self, id: &Id) -> Section {
        use BindingProperty as P;
        let editor = &self.editor;
        let name = editor.document().node_name(id).unwrap_or_default();
        let is_shown = editor.document().node_active(id);
        let facts = [
            Some(bound(say!(name), P::Name, Shown::Words(name))),
            is_shown.map(|is| bound(say!(visible), P::Visible, Shown::Is(is))),
            (editor.node_opacity(id)).map(|of| bound(say!(opacity), P::Opacity, Shown::Share(of))),
        ];
        Section {
            title: say!(layer),
            adds: None,
            lines: each(facts),
        }
    }

    fn place(&self, id: &Id) -> Section {
        use BindingProperty as P;
        let editor = &self.editor;
        let number = |name, property, value| Some(bound(name, property, Shown::Number(value)));
        let mut lines = Vec::new();
        if let Some((x, y)) = editor.node_position(id) {
            lines.push(together([
                number("X", P::PositionX, x),
                number("Y", P::PositionY, y),
            ]));
            if let Some((width, height)) = editor.node_size(id) {
                lines.push(together([
                    number(say!(width_letter), P::SizeWidth, width),
                    number(say!(height_letter), P::SizeHeight, height),
                ]));
            }
            let turn = editor.node_rotation(id);
            let points = editor.node_point_count(id);
            lines.extend(each([
                turn.and_then(|turn| number(say!(rotation), P::Rotation, turn.to_degrees())),
                (editor.node_corner_radius(id))
                    .and_then(|radius| number(say!(corner), P::CornerRadius, radius)),
                points.and_then(|count| number(say!(points), P::PointCount, count as f32)),
                (editor.node_clips_content(id))
                    .map(|is| bound(say!(clip), P::ClipsContent, Shown::Is(is))),
            ]));
        }
        Section {
            title: say!(transform),
            adds: None,
            lines,
        }
    }

    fn lettering(&self, id: &Id) -> Section {
        use BindingProperty as P;
        let editor = &self.editor;
        let number = |name, property, value| bound(name, property, Shown::Number(value));
        let one = |name, property, at, names| bound(name, property, Shown::One(at, names));
        let facts = [
            (editor.node_font_size(id)).map(|size| number(say!(size), P::FontSize, size)),
            editor.node_font_weight(id).map(|weight| {
                let at = bind::font_weight_index(weight);
                one(say!(weight), P::FontWeight, at, weights())
            }),
            (editor.node_font_italic(id))
                .map(|is| bound(say!(italic), P::FontItalic, Shown::Is(is))),
            (editor.node_line_height(id))
                .map(|height| number(say!(line_height), P::LineHeight, height)),
            (editor.node_letter_spacing(id))
                .map(|space| number(say!(letter_spacing), P::LetterSpacing, space)),
            editor.node_text_align(id).map(|align| {
                let at = at(TEXT_ALIGNS, &align);
                one(say!(align), P::TextAlign, at, text_aligns())
            }),
            editor.node_text_align_vertical(id).map(|align| {
                let at = at(TEXT_ALIGN_VERTICALS, &align);
                one(say!(vertical), P::TextAlignVertical, at, text_verticals())
            }),
        ];
        Section {
            title: say!(text),
            adds: None,
            lines: each(facts),
        }
    }

    fn paints(&self, id: &Id, target: PaintTarget) -> Option<Section> {
        use BindingProperty as P;
        let editor = &self.editor;
        let (title, paints, list, colour, kind, share) = match target {
            PaintTarget::Fill => (
                say!(fills),
                editor.node_fills(id)?,
                P::Fills,
                P::FillColor,
                P::FillKind,
                P::FillOpacity,
            ),
            PaintTarget::Stroke => (
                say!(strokes),
                editor.node_strokes(id)?,
                P::Strokes,
                P::StrokeColor,
                P::StrokeKind,
                P::StrokeOpacity,
            ),
        };
        let mut lines = Vec::new();
        for (index, paint) in paints.as_slice().iter().enumerate() {
            let here = Some(index);
            let share = entry(say!(opacity), share, here, Shown::Share(paint.opacity()));
            let facts = match paint {
                Paint::Image(_) => {
                    let picture = Shown::Picture(target, index);
                    vec![entry(say!(picture), colour, here, picture), share]
                }
                _ => vec![
                    entry(say!(colour), colour, here, Shown::Colour(swatch(paint))),
                    entry(
                        say!(kind),
                        kind,
                        here,
                        Shown::One(kind_of(paint), paint_kinds()),
                    ),
                    share,
                ],
            };
            let is_shaped = matches!(&self.mode, EditMode::Gradient(session)
                if session.edits(id, target, index));
            let is_gradient = gradient::is_gradient(paint);
            lines.push(Line {
                facts,
                removes: Some(Act::Remove(list, index)),
                shapes: is_gradient.then_some((Act::Shape(target, index), is_shaped)),
            });
            let stops = gradient::stops_of(paint).filter(|_| is_shaped);
            let count = stops.map_or(0, <[_]>::len);
            let stops = stops.into_iter().flatten().enumerate();
            lines.extend(stops.map(|(at, stop)| Line {
                facts: vec![
                    Fact {
                        name: say!(colour),
                        of: Of::StopColour(target, index, at),
                        shown: Shown::Colour(stop.color.to_rgba8()),
                    },
                    Fact {
                        name: say!(stop_place),
                        of: Of::StopPlace(target, index, at),
                        shown: Shown::Share(stop.offset),
                    },
                ],
                // A gradient keeps two.
                removes: (count > 2).then_some(Act::RemoveStop(target, index, at)),
                shapes: None,
            }));
        }
        Some(Section {
            title,
            adds: Some(Act::Add(list)),
            lines,
        })
    }

    fn outline(&self, id: &Id) -> Section {
        use BindingProperty as P;
        let editor = &self.editor;
        let number = |name, property, value| bound(name, property, Shown::Number(value));
        let one = |name, property, at, names| bound(name, property, Shown::One(at, names));
        let join = editor.node_stroke_join(id);
        let is_pointed = join.is_some_and(|join| at(STROKE_JOINS, &join) == 0);
        let miter = editor.node_stroke_miter(id).filter(|_| is_pointed);
        let dash = editor.node_stroke_dash(id);
        let facts = [
            (editor.node_stroke_width(id))
                .map(|width| number(say!(stroke_weight), P::StrokeWidth, width)),
            editor.node_stroke_align(id).map(|align| {
                let at = at(STROKE_ALIGNS, &align);
                one(say!(align), P::StrokeAlign, at, stroke_aligns())
            }),
            editor.node_stroke_cap(id).map(|cap| {
                let at = at(STROKE_CAPS, &cap);
                one(say!(stroke_cap), P::StrokeCap, at, stroke_caps())
            }),
            join.map(|join| {
                let at = at(STROKE_JOINS, &join);
                one(say!(stroke_join), P::StrokeJoin, at, stroke_joins())
            }),
            miter.map(|miter| number(say!(stroke_miter), P::StrokeMiter, miter)),
            dash.map(|dash| {
                let first = dash.first().copied().unwrap_or_default();
                number(say!(stroke_dash), P::StrokeDash, first)
            }),
        ];
        let has_a_stroke = editor.node_stroke_width(id).is_some();
        Section {
            title: say!(stroke),
            adds: None,
            lines: match has_a_stroke {
                true => each(facts),
                false => Vec::new(),
            },
        }
    }

    fn effects(&self, id: &Id) -> Vec<Section> {
        use BindingProperty as P;
        let Some(effects) = self.editor.node_effects(id) else {
            return Vec::new();
        };
        let blur = effects.blur.as_ref();
        let blurs = each([
            Some(bound(
                say!(layer_blur),
                P::LayerBlurEnabled,
                Shown::Is(blur.is_some()),
            )),
            blur.map(|blur| {
                let radius = Shown::Number(bind::blur_radius(&blur.blur));
                bound(say!(blur_radius), P::LayerBlurRadius, radius)
            }),
        ]);
        let shadows = effects.shadows.iter().enumerate();
        let shadows = shadows.flat_map(|(index, shadow)| {
            let here = Some(index);
            let of = bind::shadow_params(shadow);
            let number =
                |name, property, value| Some(entry(name, property, here, Shown::Number(value)));
            let kind = Shown::One(bind::shadow_kind_index(shadow), shadow_kinds());
            let head = Line {
                removes: Some(Act::Remove(P::Shadows, index)),
                ..together([
                    Some(entry(
                        say!(colour),
                        P::ShadowColor,
                        here,
                        Shown::Colour(of.color),
                    )),
                    Some(entry(say!(kind), P::ShadowKind, here, kind)),
                ])
            };
            [
                head,
                together([
                    number("X", P::ShadowDx, of.dx),
                    number("Y", P::ShadowDy, of.dy),
                ]),
                together([
                    number(say!(shadow_blur), P::ShadowBlur, of.blur),
                    number(say!(shadow_spread), P::ShadowSpread, of.spread),
                ]),
            ]
        });
        vec![
            Section {
                title: say!(effects),
                adds: None,
                lines: blurs,
            },
            Section {
                title: say!(shadows),
                adds: Some(Act::Add(P::Shadows)),
                lines: shadows.collect(),
            },
        ]
    }

    /// Sets what `of` is on every chosen node. What is only tried is seen and not kept, till it is
    /// kept or given up.
    pub fn sets_fact(&mut self, of: Of, value: BindingValue, phase: Phase) {
        match of {
            Of::Bound(property, entry) => self.binds(property, entry, value, phase),
            Of::StopColour(target, paint, stop) => {
                let BindingValue::Color(colour) = value else {
                    return;
                };
                self.sets_stops(target, paint, phase, "gradient.stop.color", |stops| {
                    if let Some(stop) = stops.get_mut(stop) {
                        stop.color = colour.into();
                    }
                });
            }
            Of::StopPlace(target, paint, stop) => {
                let BindingValue::Number(place) = value else {
                    return;
                };
                self.sets_stops(target, paint, phase, "gradient.stop.offset", |stops| {
                    ops::move_stop(stops, stop, place);
                });
            }
        }
        self.settle();
    }

    fn binds(
        &mut self,
        property: BindingProperty,
        entry: Option<usize>,
        value: BindingValue,
        phase: Phase,
    ) {
        let binding = Binding {
            property,
            targets: self.editor.selection().to_vec(),
            label: format!("{property:?}"),
            entry,
        };
        let begins = (self.editor.gesture_mark().is_none()).then_some(BindingPhase::Begin);
        let sets = match phase {
            Phase::Tried => BindingPhase::Preview(value),
            Phase::Kept => BindingPhase::Commit(value),
        };
        let emissions = begins.into_iter().chain([sets]);
        let emissions: Vec<Emission> = emissions
            .map(|phase| Emission {
                binding: binding.clone(),
                phase,
            })
            .collect();
        bind::apply(&mut self.editor, &emissions);
    }

    fn sets_stops(
        &mut self,
        target: PaintTarget,
        paint: usize,
        phase: Phase,
        label: &str,
        sets: impl FnOnce(&mut Vec<grida::cg::prelude::GradientStop>),
    ) {
        let Some(id) = self.editor.selection().first().cloned() else {
            return;
        };
        if phase == Phase::Tried && self.editor.gesture_mark().is_none() {
            self.editor.begin_gesture();
        }
        gradient::edit_stops(&mut self.editor, &id, target, paint, label, sets);
        if phase == Phase::Kept && self.editor.gesture_mark().is_some() {
            self.editor.commit_gesture(Some(label.to_owned()));
        }
    }

    pub fn acts(&mut self, act: Act) {
        use BindingProperty as P;
        match act {
            Act::Add(list) => {
                let add = BindingValue::ListOp(ListOp::Add);
                self.binds(list, None, add, Phase::Kept);
            }
            Act::Remove(list, index) => {
                let is_shaped = matches!(&self.mode, EditMode::Gradient(session)
                    if matches!((session.target(), list),
                        (PaintTarget::Fill, P::Fills) | (PaintTarget::Stroke, P::Strokes)));
                if is_shaped {
                    self.leave_mode();
                }
                let remove = BindingValue::ListOp(ListOp::Remove(index));
                self.binds(list, None, remove, Phase::Kept);
            }
            Act::AddStop(target, paint) => {
                self.sets_stops(
                    target,
                    paint,
                    Phase::Kept,
                    "gradient.stop.insert",
                    |stops| {
                        let place = widest_gap(stops);
                        let colour = ops::color_at(stops, place);
                        ops::insert_stop(stops, place, colour);
                    },
                );
            }
            Act::RemoveStop(target, paint, stop) => {
                self.sets_stops(
                    target,
                    paint,
                    Phase::Kept,
                    "gradient.stop.delete",
                    |stops| {
                        ops::remove_stop(stops, stop);
                    },
                );
            }
            Act::Shape(target, index) => {
                let first = self.editor.selection().first().cloned();
                let is_shaped = matches!((&self.mode, &first), (EditMode::Gradient(session), Some(id))
                    if session.edits(id, target, index));
                match first.filter(|_| !is_shaped) {
                    Some(id) => self.shape_gradient(id, target, index),
                    None => self.leave_mode(),
                }
            }
            Act::ClearBackground => {
                self.does(
                    vec![Mutation::SceneBackground { color: None }],
                    "SceneBackground",
                );
            }
        }
        self.settle();
    }
}

/// The middle of the widest gap between two stops.
fn widest_gap(stops: &[grida::cg::prelude::GradientStop]) -> f32 {
    let gaps = stops
        .windows(2)
        .map(|pair| (pair[0].offset, pair[1].offset));
    let widest = gaps.max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
    widest.map_or(0.5, |(from, to)| (from + to) / 2.)
}
