//! A colour as it is read, written and chosen: by how full and how light it is in a square, by its
//! hue and by how much shows through it on two bars. What a drag passes over is seen on the canvas
//! at once, and kept as one step once it is let go of.
use gpui::{linear_color_stop, linear_gradient};
use grida::cg::prelude::CGColor;
use view::MouseButton;

use super::*;
use crate::editor::facts::{Of, Phase, Value};

const SIDE: f32 = 208.;
const SQUARE: f32 = 144.;
const BAR: f32 = 14.;
const KNOB: f32 = 12.;
const HUES: usize = 6;

/// A colour by hue, by how full and by how light it is, each of one, and by how much of it there is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mixed {
    hue: f32,
    full: f32,
    light: f32,
    share: f32,
}

/// What of a colour a hand is on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Square,
    Hue,
    Share,
}

/// A colour being chosen, for what it is of.
pub struct Picker {
    of: Of,
    at: view::Point<Pixels>,
    mixed: Mixed,
    /// Where each part lies in the window.
    parts: [Option<Bounds<Pixels>>; 3],
    held: Option<Part>,
}

/// The colour in digits, with how much of it there is only where that isn't all.
pub fn hex(colour: CGColor) -> String {
    let CGColor { r, g, b, a } = colour;
    match a {
        u8::MAX => format!("{r:02X}{g:02X}{b:02X}"),
        _ => format!("{r:02X}{g:02X}{b:02X}{a:02X}"),
    }
}

/// The colour some digits say: three or six of them leave how much of it there is as it `was`.
pub fn read(typed: &str, was: CGColor) -> Option<CGColor> {
    let digits = typed.trim().trim_start_matches('#');
    let digits: Option<Vec<u8>> = (digits.chars())
        .map(|digit| digit.to_digit(16).map(|digit| digit as u8))
        .collect();
    let (r, g, b, a) = match digits?.as_slice() {
        [r, g, b] => (r * 17, g * 17, b * 17, was.a),
        [r, s, g, h, b, c] => (r * 16 + s, g * 16 + h, b * 16 + c, was.a),
        [r, s, g, h, b, c, a, d] => (r * 16 + s, g * 16 + h, b * 16 + c, a * 16 + d),
        _ => return None,
    };
    Some(CGColor::from_rgba(r, g, b, a))
}

impl Mixed {
    pub fn of(colour: CGColor) -> Mixed {
        let [r, g, b, share] =
            [colour.r, colour.g, colour.b, colour.a].map(|part| f32::from(part) / 255.);
        let most = r.max(g).max(b);
        let span = most - r.min(g).min(b);
        let hue = match () {
            () if span == 0. => 0.,
            () if most == r => ((g - b) / span).rem_euclid(6.),
            () if most == g => (b - r) / span + 2.,
            () => (r - g) / span + 4.,
        };
        let full = if most == 0. { 0. } else { span / most };
        Mixed {
            hue: hue / 6.,
            full,
            light: most,
            share,
        }
    }

    pub fn colour(self) -> CGColor {
        let [r, g, b] = [5., 3., 1.].map(|turn: f32| {
            let at = (turn + self.hue * 6.).rem_euclid(6.);
            self.light - self.light * self.full * at.min(4. - at).clamp(0., 1.)
        });
        let [r, g, b, a] = [r, g, b, self.share].map(|part| (part * 255.).round() as u8);
        CGColor::from_rgba(r, g, b, a)
    }

    fn with(self, part: Part, [across, down]: [f32; 2]) -> Mixed {
        match part {
            Part::Square => Mixed {
                full: across,
                light: 1. - down,
                ..self
            },
            // The end of the bar is its beginning again, so it is stopped short of.
            Part::Hue => Mixed {
                hue: across.min(0.999),
                ..self
            },
            Part::Share => Mixed {
                share: across,
                ..self
            },
        }
    }
}

impl Picker {
    pub fn of(of: Of, colour: CGColor, at: view::Point<Pixels>) -> Picker {
        Picker {
            of,
            at,
            mixed: Mixed::of(colour),
            parts: [None; 3],
            held: None,
        }
    }

    /// Mixes what the hand is on for a point of the window, if it is on any.
    fn mixes(&mut self, at: view::Point<Pixels>) -> Option<(Of, Value)> {
        let part = self.held?;
        let bounds = self.parts[part as usize]?;
        let share = |at: Pixels, from: Pixels, long: Pixels| {
            (f32::from(at - from) / f32::from(long).max(1.)).clamp(0., 1.)
        };
        let at = [
            share(at.x, bounds.origin.x, bounds.size.width),
            share(at.y, bounds.origin.y, bounds.size.height),
        ];
        self.mixed = self.mixed.with(part, at);
        Some((self.of, Value::Color(self.mixed.colour())))
    }

    pub fn drawn(&self, theme: &Theme, cx: &mut Context<Canvas>) -> AnyElement {
        let Mixed {
            hue,
            full,
            light,
            share,
        } = self.mixed;
        let pure = Mixed {
            hue,
            full: 1.,
            light: 1.,
            share: 1.,
        };
        let pure = crate::drawing::color(pure.colour());
        let whole = Mixed {
            share: 1.,
            ..self.mixed
        };
        let whole = crate::drawing::color(whole.colour());
        let blend = |angle: f32, from: Hsla, to: Hsla| {
            linear_gradient(
                angle,
                linear_color_stop(from, 0.),
                linear_color_stop(to, 1.),
            )
        };
        let layer = || div().absolute().inset_0();
        let square = div()
            .relative()
            .w(px(SIDE))
            .h(px(SQUARE))
            .child(layer().bg(pure))
            .child(layer().bg(blend(90., gpui::white(), gpui::white().opacity(0.))))
            .child(layer().bg(blend(180., gpui::black().opacity(0.), gpui::black())))
            .child(knob([full * SIDE, (1. - light) * SQUARE], theme));
        let hues = (0..HUES).map(|at| {
            let [from, to] = [at, at + 1].map(|at| hsla(at as f32 / HUES as f32, 1., 0.5, 1.));
            div().flex_1().h_full().bg(blend(90., from, to))
        });
        let hues = div()
            .relative()
            .w(px(SIDE))
            .h(px(BAR))
            .child(layer().flex().children(hues))
            .child(knob([hue * SIDE, BAR / 2.], theme));
        let shares = div()
            .relative()
            .w(px(SIDE))
            .h(px(BAR))
            .bg(theme.background)
            .child(layer().bg(blend(90., whole.opacity(0.), whole)))
            .child(layer().border_1().border_color(theme.border))
            .child(knob([share * SIDE, BAR / 2.], theme));
        let parts = [
            (Part::Square, square, say!(how_full_and_light)),
            (Part::Hue, hues, say!(hue)),
            (Part::Share, shares, say!(opacity)),
        ];
        let parts = parts.map(|(part, shown, name)| {
            let holds = cx.listener(move |view: &mut Canvas, event: &MouseDownEvent, _, cx| {
                view.mixes(Some(part), event.position, cx);
            });
            let placed = cx.listener(move |view: &mut Canvas, bounds: &Bounds<Pixels>, _, _| {
                if let Some(picker) = view.picker() {
                    picker.parts[part as usize] = Some(*bounds);
                }
            });
            let shown = shown
                .id(ElementId::Name(format!("canvas/mix:{part:?}").into()))
                .role(Role::Group)
                .aria_label(name)
                .on_mouse_down(MouseButton::Left, holds);
            view::sensor(
                ElementId::Name(format!("canvas/mix-bounds:{part:?}").into()),
                shown,
            )
            .on_bounds(placed)
        });
        let moves = cx.listener(|view: &mut Canvas, event: &MouseMoveEvent, _, cx| {
            if view.picker().is_some_and(|picker| picker.held.is_some()) {
                view.mixes(None, event.position, cx);
            }
        });
        let ends = cx.listener(|view: &mut Canvas, _: &MouseUpEvent, _, cx| view.mixed(cx));
        let ends_out = cx.listener(|view: &mut Canvas, _: &MouseUpEvent, _, cx| view.mixed(cx));
        let mixer = div()
            .id(MENU)
            .role(Role::Dialog)
            .aria_label(say!(choose_a_colour))
            .focusable()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .p(design::space::SM)
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .shadow_lg()
            .occlude()
            .children(parts)
            .on_mouse_move(moves)
            .on_mouse_up(MouseButton::Left, ends)
            .on_mouse_up_out(MouseButton::Left, ends_out);
        view::anchored()
            .position(self.at)
            .snap_to_window_with_margin(view::Edges::all(design::space::SM))
            .child(mixer)
            .into_any_element()
    }
}

/// The mark of what is chosen, its middle at `at`.
fn knob([x, y]: [f32; 2], theme: &Theme) -> Div {
    div()
        .absolute()
        .left(px(x - KNOB / 2.))
        .top(px(y - KNOB / 2.))
        .size(px(KNOB))
        .rounded_full()
        .border_2()
        .border_color(theme.background)
        .shadow_sm()
}

impl Canvas {
    fn picker(&mut self) -> Option<&mut Picker> {
        match &mut self.desk.as_mut()?.popup {
            Some(Popup::Colour(picker)) => Some(picker),
            _ => None,
        }
    }

    /// Tries the colour under the hand, which takes hold of `part` first where it names one.
    fn mixes(&mut self, part: Option<Part>, at: view::Point<Pixels>, cx: &mut Context<Self>) {
        let Some(picker) = self.picker() else {
            return;
        };
        picker.held = part.or(picker.held);
        if let Some((of, value)) = picker.mixes(at) {
            self.acts(cx, |desk, _| {
                desk.editing.sets_fact(of, value, Phase::Tried);
            });
        }
    }

    /// Keeps the colour the hand lets go of.
    fn mixed(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = self.picker() else {
            return;
        };
        if picker.held.take().is_some() {
            self.acts(cx, |desk, _| desk.editing.keeps_tried());
        }
    }
}
