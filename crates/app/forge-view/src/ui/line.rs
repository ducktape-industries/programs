//! The merge line over a change's checks: the branch it merges into, the changes that merge before
//! it, itself, and how far the checks of the front one are. As one merges the cards move up a place,
//! it goes in under the branch's mark, and the mark beats once.
use view::motion::{Curve, Motion, Pose, Timing};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::Forge;
use crate::line::{Turn, Waiting};
use crate::turned::Turned;
use crate::ui::components::id;
use crate::words;
use view::design::Ladder;

const HEIGHT: f64 = 116.;
const MARK_ROOM: f64 = 74.;
const MARK_TOP: f64 = 38.;
const DISC: f64 = 26.;
const HALO: f64 = 34.;
const NAME_TOP: f64 = 76.;
const CARD_TOP: f64 = 24.;
const CARD_HEIGHT: f64 = 62.;
const CARD_WIDTH: f64 = 128.;
const CARD_WIDTH_TOUCH: f64 = 118.;
const INSET: f64 = 14.;
const GAP: f64 = 12.;
const GROUND: f64 = 92.;
const SO_FAR: f64 = 4.;

const MOVES_UP: Timing = Timing {
    duration_ms: 520,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.35, 0.0, 0.15, 1.0]),
        spring_damping: None,
        steps: None,
    },
};
const LANDS_MS: u32 = 160;
const BEAT_MS: u32 = 260;
const SWAP_MS: u32 = 80;
const HALO_BEATS: f32 = 1.24;
const DISC_BEATS: f32 = 1.15;

pub(crate) fn render(
    forge: &Forge,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Forge>,
) -> Option<Stateful<Div>> {
    let turn = forge.turn()?;
    let (change, ..) = forge.change()?;
    let into = words::ref_label(&change.into);
    let tone = match turn {
        Turn::Merged => theme.highlight,
        Turn::Behind(_) => theme.foreground,
    };
    let said = div()
        .id(id("forge-line-turn"))
        .py(design::space::MD)
        .when(ladder.touch, |said| said.px(design::space::BLOCK))
        .text_type(ladder.body)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tone)
        .child(words::turn(turn, &into));
    let ground = div()
        .absolute()
        .top(design::rem(GROUND))
        .left_0()
        .right_0()
        .h(px(1.))
        .bg(theme.border);
    let lane = div().id(id("forge-line-lane"));
    let lane = match ladder.narrow {
        true => in_words(lane, (forge, change.n), ladder, theme, cx),
        false => lane
            .relative()
            .h(design::rem(HEIGHT))
            .overflow_hidden()
            .child(ground)
            .child(cards(forge, change.n, ladder, theme, cx))
            .child(mark(forge, into, ladder, theme, cx)),
    };
    Some(
        div()
            .id(id("forge-line"))
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(theme.border)
            .child(said)
            .child(lane),
    )
}

fn opens(
    line: Stateful<Div>,
    change: &Waiting,
    forge: &Forge,
    cx: &mut Context<Forge>,
) -> Stateful<Div> {
    let n = change.n;
    let open = cx.listener(move |forge, _: &ClickEvent, _, cx| {
        forge.open_change(Some(n), cx);
        forge.turns(Turned::Into, cx);
    });
    line.when_some(forge.change_link(n), |line, address| line.resource(address))
        .role(Role::Link)
        .aria_label(named(change))
        .focusable()
        .on_click(open)
}

fn named(change: &Waiting) -> String {
    format!("#{} {}", change.n, change.title)
}

fn in_words(
    lane: Stateful<Div>,
    (forge, mine): (&Forge, u64),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Forge>,
) -> Stateful<Div> {
    let lines = forge.line.waiting.iter().map(|change| {
        let line = div()
            .id(id(format!("forge-line-{}", change.n)))
            .text_type(ladder.secondary)
            .child(named(change));
        match change.n == mine {
            true => line.text_color(theme.highlight),
            false => opens(line, change, forge, cx)
                .min_h(ladder.hit)
                .text_color(theme.link),
        }
    });
    lane.flex()
        .flex_col()
        .gap(design::space::XS)
        .px(design::space::BLOCK)
        .pb(design::space::MD)
        .children(lines)
}

fn cards(
    forge: &Forge,
    mine: u64,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Forge>,
) -> Stateful<Div> {
    let wide = match ladder.touch {
        true => CARD_WIDTH_TOUCH,
        false => CARD_WIDTH,
    };
    let line = &forge.line;
    let left = |place: f64| design::rem(INSET + place * (wide + GAP));
    let landed = line.landed.iter().map(|change| (change, -1., None));
    let waiting = line.waiting.iter().enumerate().map(|(place, change)| {
        let passed = (place == 0).then_some(line.passed);
        (change, place as f64, passed)
    });
    let drawn = landed.chain(waiting).map(|(change, place, passed)| {
        let is_mine = change.n == mine;
        let card = card(change, is_mine, passed, ladder, theme)
            .w(design::rem(wide))
            .left(left(place));
        match is_mine {
            true => card,
            false => opens(card, change, forge, cx).hover(|style| style.bg(theme.hover)),
        }
    });
    div()
        .id(id("forge-line-cards"))
        .absolute()
        .top_0()
        .bottom_0()
        .left(design::rem(MARK_ROOM))
        .right_0()
        .overflow_x_scroll()
        .child(
            div()
                .relative()
                .h_full()
                .w(left(line.waiting.len() as f64))
                .children(drawn),
        )
}

fn card(
    change: &Waiting,
    mine: bool,
    passed: Option<f32>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let (ground, edge, name) = match mine {
        true => (theme.highlight_soft, theme.highlight, theme.highlight),
        false => (theme.surface, theme.border, theme.foreground),
    };
    let so_far = passed.map(|passed| {
        div()
            .absolute()
            .bottom(design::space::SM)
            .left(design::space::SM)
            .right(design::space::SM)
            .h(design::rem(SO_FAR))
            .bg(theme.surface_raised)
            .child(
                div()
                    .id("so-far")
                    .h_full()
                    .w(view::relative(passed))
                    .bg(theme.success)
                    .motion(design::eases(design::STROKE)),
            )
    });
    div()
        .id(id(format!("forge-line-{}", change.n)))
        .absolute()
        .top(design::rem(CARD_TOP))
        .h(design::rem(CARD_HEIGHT))
        .px(design::space::SM)
        .pt(design::space::XS)
        .bg(ground)
        .border_1()
        .border_color(edge)
        .motion(Motion {
            moves: design::slides_in(MOVES_UP).moves,
            ..design::fades_from(0., design::STROKE)
        })
        .child(
            div()
                .text_type(ladder.secondary)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(name)
                .child(format!("#{}", change.n)),
        )
        .child(
            div()
                .truncate()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(change.title.clone()),
        )
        .children(so_far)
}

fn mark(forge: &Forge, into: String, ladder: &Ladder, theme: &Theme, cx: &App) -> Stateful<Div> {
    let landed = forge.line.landed.as_ref().map(|landed| landed.n);
    let beat = landed.filter(|n| forge.line.lands.plays(*n, cx));
    let halo = round(HALO, theme.highlight_soft);
    let disc = round(DISC, theme.highlight).child(glyphs(beat, theme.background));
    let centred = |shown: AnyElement| {
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(shown)
    };
    let beats = |part: &str, to: f32, shown: Div| match beat {
        Some(n) => beats(format!("{part}-{n}"), to, shown).into_any_element(),
        None => shown.into_any_element(),
    };
    div()
        .id(id("forge-line-mark"))
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .w(design::rem(MARK_ROOM))
        .bg(theme.background)
        .child(
            div()
                .absolute()
                .top(design::rem(MARK_TOP))
                .left_0()
                .right_0()
                .h(design::rem(HALO))
                .child(centred(beats("halo", HALO_BEATS, halo)))
                .child(centred(beats("disc", DISC_BEATS, disc))),
        )
        .child(
            div()
                .absolute()
                .top(design::rem(NAME_TOP))
                .left_0()
                .right_0()
                .px(design::space::XXS)
                .truncate()
                .text_center()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(into),
        )
}

fn round(side: f64, tone: Hsla) -> Div {
    div()
        .relative()
        .flex_none()
        .size(design::rem(side))
        .rounded_full()
        .bg(tone)
}

fn glyphs(beat: Option<u64>, tone: Hsla) -> Div {
    let glyph = |name: &str| {
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(design::icon(name, design::rem(14.)).text_color(tone))
    };
    let both = div().absolute().inset_0();
    let Some(n) = beat else {
        return both.child(glyph("git-branch"));
    };
    let (lands, over) = (LANDS_MS, LANDS_MS + 2 * BEAT_MS);
    let part = |name: &str| SharedString::from(format!("{name}-{n}"));
    both.child(
        glyph("git-branch")
            .id(part("before"))
            .opacity(0.)
            .motion(design::fades_from(1., after(lands, SWAP_MS))),
    )
    .child(
        div()
            .id(part("lands"))
            .absolute()
            .inset_0()
            .motion(design::fades_from(0., after(lands, SWAP_MS)))
            .child(
                glyph("check")
                    .id("landed")
                    .opacity(0.)
                    .motion(design::fades_from(1., after(over, SWAP_MS))),
            ),
    )
    .child(
        glyph("git-branch")
            .id(part("again"))
            .motion(design::fades_from(0., after(over, SWAP_MS))),
    )
}

fn after(delay_ms: u32, duration_ms: u32) -> Timing {
    Timing {
        duration_ms,
        delay_ms,
        curve: Curve {
            bezier: Some([0., 0., 1., 1.]),
            spring_damping: None,
            steps: None,
        },
    }
}

fn beats(key: String, to: f32, shown: Div) -> Stateful<Div> {
    let sized = |scale: f32| Pose {
        scale: Some(scale),
        ..Default::default()
    };
    div()
        .id(id(key))
        .motion(design::comes_from(sized(1. / to), after(LANDS_MS, BEAT_MS)))
        .child(
            div()
                .id("settles")
                .motion(design::comes_from(
                    sized(to),
                    after(LANDS_MS + BEAT_MS, BEAT_MS),
                ))
                .child(shown),
        )
}
