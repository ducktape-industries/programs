//! Glyphs that become one another in place: a pair crossing, a glyph struck through, a check drawn
//! as a pen draws it, a lock whose shackle drops shut. Both ends stay in the tree, so nothing plays when a screen first shows one
//! and each change plays once from the look that stood.
use super::{CHANGE, DROP, HAIRLINE, KICK, LATCH, STROKE, eases, icon, rem};
use crate::prelude::*;
use crate::{Div, Rems, Stateful, Svg, Theme};
use gpui::relative;

const SHRUNK: f32 = 0.2;
const LUCIDE_GRID: f32 = 24.;
const LOCK_BODY: [f32; 4] = [0., 10., 24., 14.];
const LOCK_LEG: [f32; 4] = [5., 6., 4., 4.];
const LOCK_SHACKLE: [f32; 4] = [0., 0., 24., 10.];
const SHACKLE_RAISED: f32 = 3.5;
const LOCK_OPEN_INSET: f32 = 0.05;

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

fn part_of(
    glyph: Svg,
    id: &'static str,
    [left, top, width, height]: [f32; 4],
    raised: f32,
) -> Stateful<Div> {
    let whole = glyph
        .absolute()
        .left(relative(-left / width))
        .top(relative(-top / height))
        .w(relative(LUCIDE_GRID / width))
        .h(relative(LUCIDE_GRID / height));
    div()
        .id(id)
        .absolute()
        .left(relative(left / LUCIDE_GRID))
        .top(relative((top - raised) / LUCIDE_GRID))
        .w(relative(width / LUCIDE_GRID))
        .h(relative(height / LUCIDE_GRID))
        .overflow_hidden()
        .child(whole)
}

pub fn closing_lock(is_closed: bool, side: Rems, theme: &Theme) -> Stateful<Div> {
    let (raised, inset, tone) = match is_closed {
        true => (0., 0., theme.foreground),
        false => (SHACKLE_RAISED, LOCK_OPEN_INSET, theme.muted),
    };
    let lock = || icon("lock", side);
    let shackle = part_of(lock(), "shackle", LOCK_SHACKLE, raised).motion(eases(DROP));
    let whole = div()
        .id("whole")
        .absolute()
        .inset(relative(inset))
        .motion(eases(KICK))
        .child(part_of(lock(), "body", LOCK_BODY, 0.))
        .child(part_of(lock(), "leg", LOCK_LEG, 0.))
        .child(shackle);
    div()
        .id("closing-lock")
        .relative()
        .size(side)
        .flex_none()
        .text_color(tone)
        .motion(eases(LATCH))
        .child(whole)
}

const TICK: Rems = rem(16.);
const TICK_MARK: Rems = rem(12.);

pub fn tick(on: bool, theme: &Theme) -> Stateful<Div> {
    let (ground, edge, share) = match on {
        true => (theme.primary, theme.primary, 1.),
        false => (theme.background, theme.border_strong, 0.),
    };
    let check = icon("check", TICK_MARK).text_color(theme.primary_foreground);
    let paper = div()
        .relative()
        .size(TICK_MARK)
        .flex_none()
        .child(uncovered("stroke", check, share).left_0());
    div()
        .id("tick")
        .size(TICK)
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

const RADIO_DOT: Rems = rem(8.);

pub fn radio(on: bool, theme: &Theme) -> Stateful<Div> {
    let (edge, dot) = match on {
        true => (theme.primary, theme.primary),
        false => (theme.border_strong, theme.background),
    };
    div()
        .id("radio")
        .size(TICK)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border(HAIRLINE)
        .border_color(edge)
        .bg(theme.background)
        .motion(eases(CHANGE))
        .child(div().size(RADIO_DOT).rounded_full().bg(dot))
}
