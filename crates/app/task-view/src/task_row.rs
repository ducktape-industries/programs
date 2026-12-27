//! One task in a list: its owner's face with the tool in its hand, its title, what it stands at and
//! how old that is. Across a window, what is being done there now has a column beside it.
use view::design::{Items, Kept, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};
use working_view::lists::Look;

use crate::hands::{self, AtIt};
use crate::list::{Says, Shown};
use crate::measures::DOES_ACROSS;
use crate::read::status_word;

const MARK: f64 = 18.;

/// All a task's row is drawn from but who is at it: a row that would be drawn the same is kept.
#[derive(Clone, PartialEq)]
pub(crate) struct Drawn {
    pub(crate) id: String,
    pub(crate) address: Option<String>,
    pub(crate) shown: Shown,
    pub(crate) since: u64,
    pub(crate) is_lit: bool,
    pub(crate) turn: Option<usize>,
    pub(crate) place: usize,
    pub(crate) kept: Kept,
}

fn named(shown: &Shown, hands: &[AtIt]) -> String {
    let who = shown.who.clone().unwrap_or_default();
    let does = hands::says(hands).map(|does| {
        says!(
            format!("{who}, at work: {does}"),
            format!("{who}, 작업 중: {does}")
        )
    });
    design::heard([
        shown.row.title.clone(),
        status_word(shown.row.status).to_owned(),
        does.unwrap_or(who),
    ])
}

fn described(shown: &Shown) -> String {
    let said = match &shown.says {
        Says::Now(said) | Says::Waits(said) | Says::Stopped(said) => said.clone(),
    };
    let updated = shown.row.updated;
    let updated = says!(
        format!(
            "Updated {} {}",
            design::day(updated),
            design::clock(updated)
        ),
        format!(
            "{} {} 업데이트",
            design::day(updated),
            design::clock(updated)
        )
    );
    design::heard([updated, said])
}

pub(crate) fn row(drawn: &Drawn, hands: &[AtIt], items: &Items, look: &Look) -> Stateful<Div> {
    let Look {
        sizes,
        ladder,
        theme,
    } = look;
    let shown = &drawn.shown;
    let is_lit = drawn.is_lit && !shown.picked;
    let does = sizes.wide.then(|| {
        let says = hands::says(hands).map(|says| {
            sizes
                .lines(div(), 2)
                .text_type(sizes.small)
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.agent)
                .child(says)
        });
        div().flex_none().w(DOES_ACROSS).children(says)
    });
    let raised = theme.surface;
    let element = div()
        .id(drawn.id.clone())
        .when_some(drawn.address.clone(), |row, address| row.resource(address))
        .flex()
        .flex_none()
        .items_start()
        .gap(rem(12.))
        .px(rem(sizes.side))
        .py(sizes.above)
        .when(shown.picked, |row| row.bg(theme.accent_soft))
        .when(!shown.picked, |row| {
            row.hover(move |style| style.bg(raised))
        })
        .when(is_lit, |row| row.bg(theme.hover))
        .child(lead(shown, hands, look))
        .child(words(drawn, look))
        .children(does);
    let element = design::pressed_row(element, ladder);
    (items.item(drawn.place, element, Role::ListBoxOption))
        .aria_selected(shown.picked)
        .motion(design::appears_in_turn(drawn.turn, design::reorders()))
        .aria_label(named(shown, hands))
        .aria_description(described(shown))
}

fn lead(shown: &Shown, hands: &[AtIt], look: &Look) -> Div {
    let theme = &look.theme;
    let size = look.sizes.face;
    let mark = |icon: &str, ink: Hsla| {
        div()
            .flex_none()
            .size(size)
            .flex()
            .items_center()
            .justify_center()
            .child(design::icon(icon, rem(MARK)).text_color(ink))
    };
    match (&shown.says, &shown.worn) {
        (Says::Waits(_), _) => mark("hourglass", theme.muted).bg(theme.surface_raised),
        (Says::Stopped(_), _) => mark("triangle-alert", theme.danger).bg(theme.surface_raised),
        (Says::Now(_), None) => mark("user-plus", theme.muted)
            .rounded_full()
            .border_1()
            .border_color(theme.border_strong),
        (Says::Now(_), Some(worn)) => div()
            .relative()
            .flex_none()
            .child(design::face(
                hands::wears(worn, shown.row.status, hands),
                size,
                theme,
            ))
            .child(hands::at_the_face(hands, theme)),
    }
}

fn words(drawn: &Drawn, look: &Look) -> Div {
    let Look {
        sizes,
        ladder,
        theme,
    } = look;
    let shown = &drawn.shown;
    let title = design::beside(sizes.lines(div(), sizes.title_lines))
        .text_type(sizes.title)
        .font_weight(sizes.title_weight)
        .child(shown.row.title.clone());
    let age = div()
        .flex_none()
        .text_size(sizes.small.size)
        .line_height(sizes.title.line_h())
        .text_color(theme.muted)
        .child(design::aged("ago", drawn.since, crate::words::ago));
    let age = design::on_baseline(age, sizes.small.size, sizes.title.size);
    let (said, ink) = match &shown.says {
        Says::Now(said) | Says::Waits(said) => (said, theme.muted),
        Says::Stopped(said) => (said, theme.danger),
    };
    let said = (!said.is_empty()).then(|| {
        sizes
            .lines(div(), 2)
            .min_w_0()
            .text_type(sizes.now)
            .text_color(ink)
            .child(said.clone())
    });
    let over = design::wraps(div().flex().items_start().gap(rem(12.)), ladder);
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .child(over.child(title).child(age))
        .children(said)
}
