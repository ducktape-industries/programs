//! Glyphs that become one another in place: a pair crossing, a glyph struck through, a check drawn
//! as a pen draws it. Both ends stay in the tree, so nothing plays when a screen first shows one
//! and each change plays once from the look that stood.
use super::{CHANGE, HAIRLINE, STROKE, eases, icon};
use crate::prelude::*;
use crate::{Div, Rems, Stateful, Svg, Theme};
use gpui::relative;

const SHRUNK: f32 = 0.2;

fn crossing(id: &'static str, glyph: Svg, shown: bool) -> Stateful<Div> {
    let (inset, opacity) = match shown {
        true => (0., 1.),
        false => (SHRUNK, 0.),
    };
    div()
        .id(id)
        .absolute()
        .inset(relative(inset))
        .opacity(opacity)
        .motion(eases(CHANGE))
        .child(glyph.size_full())
}

pub fn swapped_icon(resting: Svg, swapped: Svg, is_swapped: bool, side: Rems) -> Stateful<Div> {
    div()
        .id("swapped-icon")
        .relative()
        .size(side)
        .flex_none()
        .child(crossing("resting", resting, !is_swapped))
        .child(crossing("swapped", swapped, is_swapped))
}

fn uncovered(id: &'static str, glyph: Svg, share: f32) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .top_0()
        .h_full()
        .w(relative(share))
        .overflow_hidden()
        .flex()
        .motion(eases(STROKE))
        .child(glyph)
}

pub fn struck_icon(glyph: &str, struck: bool, side: Rems) -> Stateful<Div> {
    let share = match struck {
        true => 1.,
        false => 0.,
    };
    let through = icon(&format!("{glyph}-off"), side);
    div()
        .id("struck-icon")
        .relative()
        .size(side)
        .flex_none()
        .child(
            uncovered("plain", icon(glyph, side), 1. - share)
                .right_0()
                .justify_end(),
        )
        .child(uncovered("struck", through, share).left_0())
}

pub fn tick(on: bool, side: Rems, mark: Rems, theme: &Theme) -> Stateful<Div> {
    let (ground, edge, share) = match on {
        true => (theme.primary, theme.primary, 1.),
        false => (theme.background, theme.border_strong, 0.),
    };
    let check = icon("check", mark).text_color(theme.primary_foreground);
    let paper = div()
        .relative()
        .size(mark)
        .flex_none()
        .child(uncovered("stroke", check, share).left_0());
    div()
        .id("tick")
        .size(side)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .border(HAIRLINE)
        .border_color(edge)
        .bg(ground)
        .motion(eases(CHANGE))
        .child(paper)
}
