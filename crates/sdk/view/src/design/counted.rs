//! A figure that counts up as it is first drawn. What it says on the way is written ahead, a line for
//! each step, and the run of lines moves behind a box one line tall, so the host counts and the view
//! waits on nothing.
use super::curve::come;
use super::motion::GROWS;
use super::{Type, comes_from};
use crate::motion::Pose;
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Stateful};
use gpui::{StyleRefinement, relative};

const STEPS: u32 = 16;

struct Figure<'a> {
    before: &'a str,
    value: f64,
    places: usize,
    is_grouped: bool,
    after: &'a str,
}

fn figure(said: &str) -> Option<Figure<'_>> {
    let begins = said.find(|letter: char| letter.is_ascii_digit())?;
    let (before, rest) = said.split_at(begins);
    let digits = rest
        .trim_start_matches(|letter: char| letter.is_ascii_digit() | matches!(letter, ',' | '.'));
    let (number, after) = rest.split_at(rest.len() - digits.len());
    let whole = number.trim_end_matches([',', '.']);
    let after = match whole.len() == number.len() {
        true => after,
        false => &rest[whole.len()..],
    };
    Some(Figure {
        before,
        value: whole.replace(',', "").parse().ok()?,
        places: whole.split_once('.').map_or(0, |(_, places)| places.len()),
        is_grouped: whole.contains(','),
        after,
    })
}

impl Figure<'_> {
    fn at(&self, share: f32) -> String {
        let shown = format!("{:.*}", self.places, self.value * f64::from(share));
        let shown = match self.is_grouped {
            true => grouped(&shown),
            false => shown,
        };
        format!("{}{shown}{}", self.before, self.after)
    }
}

fn grouped(number: &str) -> String {
    let (whole, places) = match number.split_once('.') {
        Some((whole, places)) => (whole, format!(".{places}")),
        None => (number, String::new()),
    };
    let whole = whole
        .parse()
        .map_or_else(|_| whole.to_owned(), super::grouped);
    whole + &places
}

pub fn counted(
    id: impl Into<ElementId>,
    said: impl Into<SharedString>,
    role: Type,
    timing: Option<Timing>,
) -> Stateful<Div> {
    let said = said.into();
    let line = role.line_h();
    let drawn = div()
        .id(id)
        .flex_none()
        .whitespace_nowrap()
        .text_type(Type {
            line: Some(line),
            ..role
        });
    let Some((timing, figure)) = timing.zip(figure(&said)) else {
        return drawn.child(said);
    };
    let bezier = timing.curve.bezier.unwrap_or(GROWS);
    let mut lines: Vec<String> = (0..STEPS)
        .map(|step| figure.at(come(bezier, step as f32 / STEPS as f32)))
        .collect();
    lines.push(said.to_string());
    let mut first = StyleRefinement::default();
    first.inset.top = Some(relative(0.).into());
    let pose = Pose {
        style: Some(first),
        ..Default::default()
    };
    let steps = Timing {
        curve: Curve {
            bezier: None,
            spring_damping: None,
            steps: Some(STEPS),
        },
        ..timing
    };
    let run = div()
        .id("run")
        .relative()
        .top(relative(-(STEPS as f32)))
        .motion(comes_from(pose, steps))
        .child(lines.join("\n"));
    drawn
        .role(Role::Label)
        .aria_label(said)
        .h(line)
        .overflow_hidden()
        .child(run)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_counts_within_its_words_and_as_finely_as_it_is_written() {
        let at = |said: &str, share: f32| figure(said).map(|figure| figure.at(share));
        assert_eq!(at("62h", 0.5).as_deref(), Some("31h"));
        assert_eq!(at("$1,200.50", 0.5).as_deref(), Some("$600.25"));
        assert_eq!(at("$12,000", 0.5).as_deref(), Some("$6,000"));
        assert_eq!(at("약 34%.", 0.5).as_deref(), Some("약 17%."));
        assert_eq!(at("none", 0.5), None);
    }
}
