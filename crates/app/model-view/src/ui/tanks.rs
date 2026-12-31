//! What there is to answer calls with, at one look: how many accounts are ready, and a tank for each in the
//! order calls use them, as full as is left of it. The agents an account answers now float on it, in a part
//! of its own that alone is drawn as they come and go.
use view::design::{Face, Ladder, Type, space, text};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful};

use super::caption;
use crate::sifted::same_provider;
use crate::words::{self, First, Stand, Told};
use crate::{Models, key, registered};

const TALL: f64 = 112.;
const NARROWEST: f64 = 34.;
const FOR_THE_PROVIDER: f64 = 44.;
const WIDEST: f64 = 96.;
const BETWEEN: f64 = 4.;

/// How deep a face stands in what it floats on.
const SUNK: f64 = 5.;
const OVERLAP: Rems = design::rem(4.);

const RUNS_LOW: u32 = words::ALL_OF_IT / 5;

/// How strong the blue of what is left is while nobody draws on it.
const AT_REST: f32 = 0.62;

const WITH_NO_ACCOUNT: usize = 3;
const EMPTY_TALL: Rems = design::rem(84.);
const EMPTY_WIDE: Rems = design::rem(72.);

struct Sizes {
    face: Face,
    faces: usize,
    apart: Rems,
}

impl Sizes {
    fn of(ladder: &Ladder) -> Sizes {
        match ladder.touch {
            true => Sizes {
                face: ladder.avatar_inline,
                faces: 2,
                apart: design::rem(14.),
            },
            false => Sizes {
                face: ladder.avatar_detail,
                faces: 3,
                apart: space::XL,
            },
        }
    }
}

/// The colour of what is left of an account, in its tank and on its bar alike.
pub(super) fn ink(told: &Told, is_at_work: bool, theme: &Theme) -> Hsla {
    let runs_low = told.left.part.is_some_and(|part| part <= RUNS_LOW);
    match (told.standing.stand.takes_calls(), runs_low, is_at_work) {
        (false, ..) => theme.faint,
        (true, true, _) => theme.warning,
        (true, false, true) => theme.highlight,
        (true, false, false) => {
            let drawn = theme.highlight.opacity(AT_REST);
            theme.highlight_soft.blend(drawn)
        }
    }
}

/// What the page says first: of several accounts how many are ready, of one how much is left.
pub(super) fn first(held: &[Told], add: Option<AnyElement>, theme: &Theme, ladder: &Ladder) -> Div {
    let First {
        before,
        big,
        after,
        under,
    } = First::of(held);
    let heard = [&*before, &*big, &*after];
    let heard = heard.into_iter().filter(|words| !words.is_empty());
    let heard: Vec<&str> = heard.collect();
    let heard = heard.join(" ");
    let small = |words: String| {
        let is_said = !words.is_empty();
        is_said.then(|| {
            let words = worded(ladder.title, theme.muted, words);
            design::on_baseline(words, ladder.title.size, ladder.large.size)
        })
    };
    let line = div()
        .id("accounts-ready")
        .role(Role::Heading)
        .aria_level(1)
        .aria_label(heard)
        .flex()
        .items_center()
        .gap_x(space::SM);
    let line = design::wraps(line, ladder)
        .children(small(before))
        .child(worded(ladder.large, theme.foreground, big).font_weight(FontWeight::SEMIBOLD))
        .children(small(after));
    let head = div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(space::LG)
        .child(design::beside(line))
        .children(add);
    let under = under.map(|under| caption(under, theme, ladder).id("accounts-next"));
    div().flex().flex_col().child(head).children(under)
}

fn worded(size: Type, colour: Hsla, words: impl Into<SharedString>) -> Div {
    div().text_type(size).text_color(colour).child(words.into())
}

/// A tank for each account in the order calls use them, whichever the list under them shows.
pub(super) fn tanks(
    view: &Models,
    held: &[Told],
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let mut row = div()
        .id("accounts-tanks")
        .flex()
        .gap(Sizes::of(ladder).apart)
        .overflow_x_scroll();
    for same in held.chunk_by(same_provider) {
        let called = words::provider(&same[0].account.provider, view.served.ways());
        let tanks = same.iter().map(|told| tank(view, told, cx, theme));
        let tanks: Vec<_> = tanks.collect();
        let many = same.len() as f64;
        let least = many * (NARROWEST + BETWEEN) - BETWEEN;
        let mut of_it = div()
            .flex_1()
            .min_w(design::rem(least.max(FOR_THE_PROVIDER)))
            .max_w(design::rem(many * (WIDEST + BETWEEN) - BETWEEN))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .gap(design::rem(BETWEEN))
                    .children(tanks),
            )
            .child(
                worded(text::SECONDARY, theme.muted, called)
                    .pt(space::XS)
                    .border_t_1()
                    .border_color(theme.border)
                    .truncate(),
            );
        of_it.style().flex_grow = Some(many as f32);
        row = row.child(of_it);
    }
    row
}

fn tank(view: &Models, told: &Told, cx: &mut Context<Models>, theme: &Theme) -> Stateful<Div> {
    let slug = key(&registered(told));
    let said = format!("{}, {}", words::title(told), words::how_full(told));
    div()
        .id(SharedString::from(format!("account-tank-{slug}")))
        .role(Role::Image)
        .aria_label(said.clone())
        .tooltip(design::tip(said, *theme))
        .motion(design::reorders())
        .flex_1()
        .min_w(design::rem(NARROWEST))
        .max_w(design::rem(WIDEST))
        .flex()
        .flex_col()
        .children(level(view, told, cx))
        .child(foot(told, theme))
}

/// How much is in the tank, and whom it is drawn for now.
fn level(view: &Models, told: &Told, cx: &mut Context<Models>) -> Option<Memo> {
    let at_work = view.at_work.clone()?;
    let account = registered(told);
    let id = SharedString::from(format!("account-level-{}", key(&account)));
    Some(cx.part(id.clone(), move |view, window, cx| {
        let theme = *cx.global::<Theme>();
        let sizes = Sizes::of(&window.ladder());
        let asked = account.clone();
        let (working, askers) = at_work.tells(move |at_work| {
            let now = at_work.of(&asked.provider, &asked.name);
            (now.calls > 0, now.askers)
        });
        let told = view.told(&account);
        let part = told
            .filter(|told| told.standing.stand.takes_calls())
            .and_then(|told| told.left.part);
        let full = f64::from(part.unwrap_or_default()) / f64::from(words::ALL_OF_IT);
        let ink = told.map(|told| ink(told, working, &theme));
        let from_the_floor = |tall: f64| {
            let layer = div().absolute().left_0().right_0().bottom_0();
            layer.h(design::rem(tall))
        };
        let fill = from_the_floor(TALL * full)
            .id("fill")
            .when_some(ink, |fill, ink| fill.bg(ink))
            .motion(design::changes());
        let many = askers.len().min(sizes.faces);
        let side = sizes.face.side;
        let faces = askers.iter().take(many).enumerate().map(|(at, asker)| {
            let wearer = view.owners.faces().of(*asker);
            let face = design::face(wearer, sizes.face, &theme)
                .id(SharedString::from(format!("asker-{asker}")))
                .motion(design::appears());
            let place = match at + 1 == many {
                true => div().flex_none().w(side),
                false => div().flex_1().min_w(px(0.)).max_w(side - OVERLAP),
            };
            place.child(face)
        });
        let faces = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(design::rem((TALL * full - SUNK).max(0.)))
            .flex()
            .justify_center()
            .children(faces);
        div()
            .id(id.clone())
            .relative()
            .w_full()
            .h(design::rem(TALL) + sizes.face.side)
            .child(from_the_floor(TALL).bg(theme.surface_raised))
            .child(fill)
            .child(faces)
    }))
}

/// What stands under a tank: how much is in it, when it fills up again, or that somebody has to look.
fn foot(told: &Told, theme: &Theme) -> Div {
    let stand = told.standing.stand;
    let line = div()
        .py(space::XS)
        .flex()
        .flex_col()
        .items_center()
        .text_center()
        .text_type(text::SECONDARY);
    let sign = |name: &str, colour: Hsla| {
        let side = design::rem(14.);
        let sign = design::icon(name, side).text_color(colour);
        div()
            .h(text::SECONDARY.line_h())
            .flex()
            .items_center()
            .child(sign)
    };
    match (stand, &told.left.back) {
        (Stand::Limited, Some(back)) => line.text_color(theme.warning).child(back.short.clone()),
        (Stand::Limited, None) => line.child(sign("clock", theme.warning)),
        (Stand::Waiting, _) => line.child(sign("clock", theme.muted)),
        (Stand::NotReached, _) => line.child(sign("circle-alert", theme.warning)),
        (Stand::Ready, _) => line.text_color(theme.muted).child(
            told.left
                .part
                .map_or_else(|| "—".to_owned(), words::percent),
        ),
        (Stand::SignedOut | Stand::KeyRefused | Stand::Refused | Stand::NotRunning, _) => {
            line.child(sign("circle-alert", theme.danger))
        }
    }
}

/// What stands for the accounts while the network has none.
pub(super) fn nobody(add: Option<AnyElement>, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    const MOST: Rems = design::rem(460.);
    let tanks = (0..WITH_NO_ACCOUNT).map(|_| {
        let tank = div().w(EMPTY_WIDE).h(EMPTY_TALL);
        tank.bg(theme.surface_raised)
    });
    let title = worded(ladder.title, theme.foreground, say!(no_ai_account_yet))
        .font_weight(FontWeight::SEMIBOLD);
    div()
        .id("accounts-empty")
        .flex()
        .flex_col()
        .gap(space::LG)
        .child(div().flex().gap(space::XS).children(tanks))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(space::XXS)
                .max_w(MOST)
                .child(title)
                .child(caption(
                    say!(agents_answer_through_ai_account),
                    theme,
                    ladder,
                )),
        )
        .children(add.map(|add| div().flex().child(add)))
}
