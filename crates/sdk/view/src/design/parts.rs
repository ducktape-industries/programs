//! The parts a desktop pane reads its state by: a number under its label
//! ([`figure`]), a meter in the Agents form ([`meter`]) over its [`bar`] and a
//! state as a dot and a word ([`status`]).
use super::{Ladder, Type, placeholder, rem, space, widths};
use crate::prelude::*;
use crate::{Div, FontWeight, Hsla, Pixels, Rems, Stateful, px, relative};

pub(super) const DOT: Rems = rem(6.);
const TRACK: Rems = rem(4.);
const WARNING_FROM: f32 = 0.8;
const DANGER_FROM: f32 = 1.;
const VALUE_W: Pixels = px(72.);
const NOTE_W: Pixels = px(120.);

/// What a state means, which picks its dot's colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Working as it should: ready, in sync, passed.
    Good,
    /// Wants a look soon: behind, stopping, missed.
    Warning,
    /// Broken, refused or used up: failed, lost, spent.
    Danger,
    /// No judgement either way: idle, usable, waiting.
    Quiet,
}

impl Tone {
    pub fn colour(self, theme: &Theme) -> Hsla {
        match self {
            Tone::Good => theme.success,
            Tone::Warning => theme.warning,
            Tone::Danger => theme.danger,
            Tone::Quiet => theme.faint,
        }
    }
}

pub fn status(
    id: impl Into<ElementId>,
    word: impl Into<SharedString>,
    tone: Tone,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(space::XS)
        .text_color(theme.foreground)
        .child(dot(tone, theme))
        .child(word.into())
}

pub fn dot(tone: Tone, theme: &Theme) -> Div {
    div()
        .flex_none()
        .size(DOT)
        .rounded_full()
        .bg(tone.colour(theme))
}

pub fn figure(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Figure {
    Figure {
        id: id.into(),
        label: label.into(),
        value: value.into(),
        note: None,
        note_waits: false,
        waiting: false,
        rolls: false,
        ladder: *ladder,
        theme: *theme,
    }
}

/// A number with its sentence-case label above it and, if it needs one, a
/// note under it, the number in the UI face; where the number is still being
/// read the shapes of the two stand, and its note says what is read to a screen
/// reader alone; a note that is still read under a number that is not is its own shape
/// ([`Figure::note_to_come`]); one that changes while it is watched rolls
/// ([`rolling`](super::rolling)). A note's digits are of one width, so one that counts
/// on keeps to its lines.
pub struct Figure {
    id: ElementId,
    label: SharedString,
    value: SharedString,
    note: Option<SharedString>,
    note_waits: bool,
    waiting: bool,
    rolls: bool,
    ladder: Ladder,
    theme: Theme,
}

impl Figure {
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn note_to_come(mut self, label: impl Into<SharedString>) -> Self {
        self.note_waits = true;
        self.note(label)
    }

    pub fn waiting(mut self) -> Self {
        self.waiting = true;
        self
    }

    pub fn rolls(mut self) -> Self {
        self.rolls = true;
        self
    }
}

impl IntoElement for Figure {
    type Element = Stateful<Div>;
    fn into_element(self) -> Self::Element {
        let (ladder, theme) = (self.ladder, self.theme);
        let said: Vec<&str> = [Some(&self.label), Some(&self.value), self.note.as_ref()]
            .into_iter()
            .flatten()
            .map(AsRef::as_ref)
            .collect();
        let said: SharedString = said.join(", ").into();
        let shape = |id: &'static str, role: Type, width: Pixels| {
            let line = placeholder::line(role, width, theme.surface_raised);
            line.id(id).motion(super::pulses()).into_any_element()
        };
        let value = match (self.waiting, self.rolls) {
            (true, _) => shape("value", ladder.title, VALUE_W),
            (false, true) => super::rolling("value", self.value, ladder.title).into_any_element(),
            (false, false) => self.value.into_any_element(),
        };
        div()
            .id(self.id)
            .role(Role::Label)
            .aria_label(said.clone())
            .aria_value(said)
            .aria_busy(self.waiting | self.note_waits)
            .flex()
            .flex_col()
            .gap(space::XXS)
            .min_w_0()
            .child(
                div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(self.label),
            )
            .child(
                div()
                    .text_type(ladder.title)
                    .min_h(ladder.title.line_h())
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(value),
            )
            .children(self.note.map(|note| {
                match self.waiting | self.note_waits {
                    true => shape("note", ladder.secondary, NOTE_W),
                    false => div()
                        .id("note")
                        .text_type(ladder.secondary)
                        .figures()
                        .min_h(ladder.secondary.line_h())
                        .text_color(theme.muted)
                        .child(note)
                        .into_any_element(),
                }
            }))
    }
}

pub fn bar(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    share: f32,
    colour: Hsla,
    theme: &Theme,
) -> Stateful<Div> {
    let share = whole(share);
    track(share, colour, theme)
        .id(id)
        .role(Role::ProgressIndicator)
        .aria_label(label)
        .aria_numeric_value(f64::from(share))
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(1.)
}

fn track(share: f32, colour: Hsla, theme: &Theme) -> Div {
    div().relative().w_full().h(TRACK).bg(theme.border).child(
        div()
            .id("fill")
            .h_full()
            .w(relative(share))
            .bg(colour)
            .motion(super::changes()),
    )
}

fn whole(share: f32) -> f32 {
    match share.is_nan() {
        true => 0.,
        false => share.clamp(0., 1.),
    }
}

/// The column of what a meter in a line measures. It gives way before the bar does.
const MEASURED: Rems = rem(176.);
const BAR_AT_LEAST: Rems = rem(48.);

pub fn meter(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    reading: impl Into<SharedString>,
    share: f32,
    ladder: &Ladder,
    theme: &Theme,
) -> Meter {
    Meter {
        id: id.into(),
        label: label.into(),
        reading: reading.into(),
        share: whole(share),
        note: None,
        beside: None,
        rests: false,
        tone: None,
        stop: None,
        in_a_line: false,
        ladder: *ladder,
        theme: *theme,
    }
}

/// What a share of a limit measures and its reading on one line, a full
/// width bar under them that turns the warning colour from 80% and the
/// danger colour when used up, and a note under the bar if it needs one,
/// with other words at the far end of its line, or under it where both have no room there.
///
/// [`in_a_line`](Meter::in_a_line), for a list of them, puts all of it on one line, each column but the
/// bar's as wide as in every other such meter and held where a meter says nothing there. So the bars of
/// the list are as long as each other, whatever each meter says. Where a line has no room for the words
/// beside the note, and then for the note, they go under it: the note under what is measured, the other
/// words under the bar.
pub struct Meter {
    id: ElementId,
    label: SharedString,
    reading: SharedString,
    share: f32,
    note: Option<SharedString>,
    beside: Option<SharedString>,
    rests: bool,
    tone: Option<Tone>,
    stop: Option<f32>,
    in_a_line: bool,
    ladder: Ladder,
    theme: Theme,
}

impl Meter {
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }
    pub fn beside_the_note(mut self, words: impl Into<SharedString>) -> Self {
        self.beside = Some(words.into());
        self
    }
    /// Nothing is taken of what it measures while `rests`: the bar and its words step back behind those of
    /// the meters around it that move, and the note, which says until when, stands out.
    pub fn rests(mut self, rests: bool) -> Self {
        self.rests = rests;
        self
    }
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }
    pub fn stop(mut self, at: f32) -> Self {
        self.stop = Some(at.clamp(0., 1.));
        self
    }
    pub fn in_a_line(mut self) -> Self {
        self.in_a_line = true;
        self
    }
}

fn grown(part: Div, share: f32) -> Div {
    let mut part = part;
    part.style().flex_grow = Some(share);
    part
}

impl IntoElement for Meter {
    type Element = Stateful<Div>;
    fn into_element(self) -> Self::Element {
        let (ladder, theme, share) = (self.ladder, self.theme, self.share);
        let colour = match (self.tone, share) {
            _ if self.rests => theme.faint,
            (Some(Tone::Good | Tone::Quiet), _) => theme.foreground,
            (Some(tone), _) => tone.colour(&theme),
            (None, share) if share >= DANGER_FROM => theme.danger,
            (None, share) if share >= WARNING_FROM => theme.warning,
            (None, _) => theme.foreground,
        };
        let stop = self.stop.map(|at| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .child(grown(div(), at))
                .child(
                    div()
                        .id(SharedString::from(format!("{}-stop", self.id)))
                        .flex_none()
                        .w(space::HAIR)
                        .h_full()
                        .bg(theme.foreground),
                )
                .child(grown(div(), 1. - at))
        });
        let track = track(share, colour, &theme).children(stop);
        let (label, reading) = (self.label.clone(), self.reading.clone());
        let said: Vec<&str> = self
            .note
            .iter()
            .chain(&self.beside)
            .map(|words| &**words)
            .collect();
        let described = (!said.is_empty()).then(|| SharedString::from(said.join(" · ")));
        let note = self.note.map(|note| {
            let note = div().max_w_full().child(note);
            note.when(self.rests, |note| note.text_color(theme.foreground))
        });
        let line = || div().text_type(ladder.secondary).text_color(theme.muted);
        let named = div()
            .flex()
            .text_type(ladder.secondary)
            .when(self.rests, |named| named.text_color(theme.muted));
        let how_much = div().flex_none().child(self.reading);
        let meter = div()
            .id(self.id)
            .role(Role::Meter)
            .aria_label(label)
            .aria_value(reading)
            .aria_numeric_value(f64::from(share))
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(1.)
            .when_some(described, |meter, words| meter.aria_description(words))
            .flex()
            .gap_y(space::HAIR)
            .min_w_0();
        if self.in_a_line {
            let named = named
                .flex_1()
                .flex_basis(widths::DETAIL)
                .min_w_0()
                .items_center()
                .gap(space::LG)
                .child(div().w(MEASURED).min_w_0().child(self.label))
                .child(div().flex_1().min_w(BAR_AT_LEAST).child(track))
                .child(how_much.w(widths::NUMBER).text_right());
            let column = || line().flex_none().w(widths::COLUMN);
            return meter
                .flex_wrap()
                .gap_x(space::LG)
                .child(named)
                .child(column().children(note))
                .child(column().children(self.beside));
        }
        let under = match self.beside {
            None => note.map(|note| line().child(note)),
            Some(beside) => {
                let line = line().flex().flex_wrap().justify_between().gap_x(space::LG);
                let beside = div().max_w_full().child(beside);
                Some(line.children(note).child(beside))
            }
        };
        let named = named
            .justify_between()
            .gap(space::XS)
            .child(super::one_line(div().min_w_0(), &ladder).child(self.label))
            .child(how_much);
        meter.flex_col().child(named).child(track).children(under)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::POINTER;
    use crate::wire;

    fn lower_styled(element: impl IntoElement) -> (wire::Node, wire::Styles) {
        let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| element);
        (node, styles)
    }

    fn look(node: &wire::Node, styles: &wire::Styles) -> gpui::StyleRefinement {
        styles[node.style().expect("a styled node")].clone()
    }

    #[test]
    fn a_status_dot_takes_its_tones_colour_and_its_word_the_foreground() {
        let theme = Theme::light();
        for (tone, colour) in [
            (Tone::Good, theme.success),
            (Tone::Warning, theme.warning),
            (Tone::Danger, theme.danger),
            (Tone::Quiet, theme.faint),
        ] {
            let (node, styles) = lower_styled(status("state", "Ready", tone, &theme));
            let [dot, wire::Node::Text(word)] = node.children() else {
                panic!("a dot and a word: {node:?}");
            };
            assert_eq!(look(dot, &styles).background, Some(colour.into()));
            assert_eq!(word.content, "Ready");
            assert_eq!(look(&node, &styles).text.color, Some(theme.foreground));
        }
    }

    #[test]
    fn a_figure_still_being_read_draws_its_label_and_says_the_rest() {
        let theme = Theme::light();
        let drawn = |waiting: bool| {
            let figure = figure("state", "Program state", "-", &POINTER, &theme).note("Counting");
            let figure = if waiting { figure.waiting() } else { figure };
            let (node, _) = lower_styled(figure);
            let said = node
                .interactivity()
                .and_then(|held| held.aria.label.clone());
            assert_eq!(said.as_deref(), Some("Program state, -, Counting"));
            let mut words = Vec::new();
            texts(&node, &mut words);
            words
        };
        assert_eq!(drawn(false), ["Program state", "-", "Counting"]);
        assert_eq!(drawn(true), ["Program state"]);
    }

    #[cfg(feature = "laid")]
    #[test]
    fn what_stands_under_a_figure_does_not_move_when_it_is_read() {
        let theme = Theme::light();
        for ladder in [&crate::design::TOUCH, &POINTER] {
            let under = |waiting: bool| {
                let figure = figure("rate", "Transactions", "1.2 / s", ladder, &theme);
                let figure = figure.note("24 in blocks 1–20");
                let figure = if waiting { figure.waiting() } else { figure };
                let next = div().id("under");
                let (node, styles) = lower_styled(div().child(figure).child(next));
                let laid = crate::testing::laid::laid(&node, &styles, 300.);
                laid.place("under").expect("what stands under it").top
            };
            assert_eq!(under(true), under(false));
        }
    }

    #[test]
    fn a_figure_whose_note_alone_is_read_draws_its_number() {
        let theme = Theme::light();
        let figure = figure("next", "Next out", "42", &POINTER, &theme);
        let (node, _) = lower_styled(figure.note_to_come("Reading the queue"));
        let held = node.interactivity().expect("a figure");
        assert!(held.aria.busy);
        let said = held.aria.label.as_deref();
        assert_eq!(said, Some("Next out, 42, Reading the queue"));
        let mut words = Vec::new();
        texts(&node, &mut words);
        assert_eq!(words, ["Next out", "42"]);
    }

    #[test]
    fn a_figures_note_asks_for_digits_of_one_width_so_a_count_keeps_its_lines() {
        let theme = Theme::light();
        let figure = figure("save", "Save interval", "5 s", &POINTER, &theme);
        let (node, styles) = lower_styled(figure.note("mean of heights 2,354-2,417"));
        let [_, _, note] = node.children() else {
            panic!("a label, a value and a note: {node:?}");
        };
        let features = look(note, &styles).text.font_features;
        assert_eq!(features.expect("features").0[..], [("tnum".to_owned(), 1)]);
    }

    fn texts(node: &wire::Node, into: &mut Vec<String>) {
        if let wire::Node::Text(words) = node {
            into.push(words.content.to_string());
        }
        node.children().iter().for_each(|child| texts(child, into));
    }

    #[test]
    fn a_meter_told_its_tone_takes_it_and_draws_its_stop_across_the_track() {
        let theme = Theme::light();
        let (node, styles) = lower_styled(
            meter("weekly", "weekly", "40%", 0.4, &POINTER, &theme)
                .tone(Tone::Danger)
                .stop(0.9),
        );
        let [_, track] = node.children() else {
            panic!("a named row and a track: {node:?}");
        };
        let [fill, stop] = track.children() else {
            panic!("a fill and a stop: {track:?}");
        };
        assert_eq!(look(fill, &styles).background, Some(theme.danger.into()));
        let [before, mark, after] = stop.children() else {
            panic!("the stop's offset, its mark and the rest: {stop:?}");
        };
        assert_eq!(look(before, &styles).flex_grow, Some(0.9));
        assert_eq!(
            look(mark, &styles).background,
            Some(theme.foreground.into())
        );
        assert!((look(after, &styles).flex_grow.unwrap() - 0.1).abs() < 1e-6);
    }

    #[test]
    fn a_meter_fills_its_share_and_warns_from_80_and_alarms_when_used_up() {
        let theme = Theme::light();
        let fill = |share: f32| {
            let (node, styles) =
                lower_styled(meter("cpu", "CPU", "1 of 2", share, &POINTER, &theme));
            let [_, track] = node.children() else {
                panic!("a named row and a track: {node:?}");
            };
            let [fill] = track.children() else {
                panic!("a fill alone: {track:?}");
            };
            let fill = look(fill, &styles);
            (fill.background, fill.size.width)
        };
        let wide = |share: f32| Some(relative(share).into());
        assert_eq!(fill(0.5), (Some(theme.foreground.into()), wide(0.5)));
        assert_eq!(fill(0.8).0, Some(theme.warning.into()));
        assert_eq!(fill(0.99).0, Some(theme.warning.into()));
        assert_eq!(fill(1.).0, Some(theme.danger.into()));
        assert_eq!(fill(1.4), (Some(theme.danger.into()), wide(1.)));
        assert_eq!(fill(-1.).1, wide(0.));
        assert_eq!(fill(f32::NAN).1, wide(0.));
    }

    #[test]
    fn a_meter_at_rest_steps_back_and_its_note_stands_out_beside_other_words() {
        let theme = Theme::light();
        let full = meter("weekly", "7 days", "100% used", 1., &POINTER, &theme);
        let full = full.note("Resets 3 PM").beside_the_note("As of 1 PM");
        let (node, styles) = lower_styled(full.rests(true));
        let heard = node
            .interactivity()
            .and_then(|heard| heard.aria.description.clone());
        assert_eq!(heard.as_deref(), Some("Resets 3 PM · As of 1 PM"));
        let [named, track, under] = node.children() else {
            panic!("a named row, a track and what is under it: {node:?}");
        };
        let [fill] = track.children() else {
            panic!("a fill alone: {track:?}");
        };
        assert_eq!(look(fill, &styles).background, Some(theme.faint.into()));
        assert_eq!(look(named, &styles).text.color, Some(theme.muted));
        let [note, beside] = under.children() else {
            panic!("the note and the words beside it: {under:?}");
        };
        assert_eq!(look(note, &styles).text.color, Some(theme.foreground));
        assert_eq!(look(beside, &styles).text.color, None);
    }

    #[cfg(feature = "laid")]
    #[test]
    fn meters_in_a_line_have_bars_as_long_as_each_other_whatever_each_says() {
        let theme = Theme::light();
        let full = |label: &str, reading: &str| meter("m", label, reading, 1., &POINTER, &theme);
        let bar = |meter: Meter, width: f32| {
            let (node, styles) = lower_styled(meter.in_a_line());
            let laid = crate::testing::laid::laid(&node, &styles, width);
            laid.place("fill").expect("the whole of the bar")
        };
        for width in [280., 430., 600., 700., 980.] {
            let short = bar(full("7 days", "2%"), width);
            assert!(short.right - short.left >= 48., "{width}: {short:?}");
            let long = full("5 hours, Claude and GPT models", "100% used");
            let long = long.note("Resets 31 Dec 5:00 PM");
            let long = bar(long.beside_the_note("As of 5:47 PM · used since"), width);
            let ends = |bar: crate::testing::laid::Place| (bar.left, bar.right);
            assert_eq!(ends(short), ends(long), "{width}");
        }
    }

    #[test]
    fn a_bar_says_how_far_and_eases_its_fill_to_each_new_share() {
        let theme = Theme::light();
        let bar = bar("upload", "Uploading", 0.62, theme.foreground, &theme);
        let (node, styles) = lower_styled(bar);
        let said = node.interactivity().expect("a named bar");
        assert_eq!(said.role, Some(Role::ProgressIndicator));
        assert_eq!(said.aria.label.as_deref(), Some("Uploading"));
        assert_eq!(said.aria.numeric_value, Some(f64::from(0.62f32)));
        let [fill] = node.children() else {
            panic!("a fill alone: {node:?}");
        };
        assert_eq!(look(fill, &styles).size.width, Some(relative(0.62).into()));
        let motion = fill.interactivity().and_then(|fill| fill.motion.as_ref());
        assert_eq!(
            motion.and_then(|motion| motion.change.clone()),
            Some(crate::design::CHANGE)
        );
    }
}
