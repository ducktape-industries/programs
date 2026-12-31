//! One thing on the days, however it is drawn: its colours, what leads it, whose faces stand in it,
//! and the press that opens it.
use abi::AccountNumber;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Hsla, Stateful};

use super::{Look, here};
use crate::days::Day;
use crate::drawn::{Drawn, Lead, Tone};
use crate::held::Of;
use crate::offers::On;
use crate::{Calendar, Route, words};

/// The least of a name that is worth reading beside what leads it.
const NAME_W: f64 = 40.;
/// How many faces stand in one thing before they are counted, where nothing stands beside them.
pub(super) const FACES: usize = 4;

/// What a thing is drawn in.
pub(super) struct Colours {
    pub(super) ground: Hsla,
    /// The line at its beginning.
    pub(super) edge: Hsla,
    pub(super) name: Hsla,
}

pub(super) fn colours(drawn: &Drawn, theme: &Theme) -> Colours {
    match (drawn.tone, drawn.is_over) {
        (Tone::Early | Tone::Late, _) => Colours {
            ground: theme.danger_soft,
            edge: theme.danger,
            name: theme.danger,
        },
        (Tone::Works, _) => Colours {
            ground: theme.highlight_soft,
            edge: theme.highlight,
            name: theme.highlight,
        },
        (Tone::Plain, true) => Colours {
            ground: theme.surface,
            edge: theme.border_strong,
            name: theme.muted,
        },
        (Tone::Plain, false) => Colours {
            ground: theme.surface_raised,
            edge: theme.foreground,
            name: theme.foreground,
        },
    }
}

/// While an event is open, what neither leads to it nor waits for it steps back.
pub(super) fn steps_back(view: &Calendar, of: &Of) -> bool {
    let Some(open) = view.open.of() else {
        return false;
    };
    let joined = view.open.joined();
    let is_joined = matches!(of, Of::Event(event, _) if joined.contains(event));
    !joined.is_empty() & (*of != open) & !is_joined
}

/// Whether it is the one that is open, or that a menu is of.
pub(super) fn stands_out(view: &Calendar, of: &Of) -> bool {
    let is_open = matches!(view.route, Route::Event(..)) & (view.open.of().as_ref() == Some(of));
    is_open | here::is_about(view, of)
}

pub(super) fn face(view: &Calendar, account: AccountNumber, look: Look) -> Div {
    let wearer = view.accounts.faces().of(account);
    let face = design::face(wearer, look.ladder.avatar_inline, look.theme);
    div().flex_none().child(face)
}

/// The first of them side by side, and how many more there are.
pub(super) fn faces(
    view: &Calendar,
    who: &[AccountNumber],
    of: usize,
    most: usize,
    look: Look,
) -> Option<Div> {
    if who.is_empty() {
        return None;
    }
    let shown = who
        .iter()
        .take(most)
        .map(|account| face(view, *account, look));
    let more = of.saturating_sub(who.len().min(most));
    let more = (more > 0).then(|| design::quiet(format!("+{more}"), look.theme));
    Some(
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(space::HAIR)
            .children(shown)
            .children(more),
    )
}

pub(super) fn lead(view: &Calendar, drawn: &Drawn, name: Hsla, look: Look) -> Option<AnyElement> {
    match &drawn.lead {
        Lead::Nothing => None,
        Lead::Face(account) => Some(face(view, *account, look).into_any_element()),
        Lead::Icon(icon) => {
            let icon = design::icon(icon, look.ladder.icon_row).text_color(name);
            Some(div().flex_none().child(icon).into_any_element())
        }
    }
}

/// A thing in one line: what leads it and its name. Where a day is too narrow for both, the name has the
/// line to itself: what leads it comes after it and wraps to a second line, which nobody sees.
pub(super) fn line(view: &Calendar, drawn: &Drawn, name: Hsla, look: Look) -> Div {
    let title = div()
        .flex_1()
        .flex_basis(design::rem(NAME_W))
        .min_w_0()
        .truncate()
        .text_color(name)
        .when(drawn.is_off, Styled::line_through)
        .child(drawn.title.clone());
    let line = div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(space::XS)
        .child(title);
    let Some(lead) = lead(view, drawn, name, look) else {
        return line;
    };
    let ladder = look.ladder;
    let high = ladder.secondary.line_h().0.max(ladder.avatar_inline.side.0);
    line.h(view::Rems(high))
        .overflow_hidden()
        .flex_row_reverse()
        .flex_wrap()
        .child(lead)
}

/// What it is known by on one of its days. The first has the name it keeps wherever it is taken, so
/// that who moved it by the keys still stands on it.
pub(super) fn id_on(drawn: &Drawn, day: Day) -> String {
    match drawn.starts.day == day {
        true => drawn.of.id(),
        false => format!("{}-{day}", drawn.of.id()),
    }
}

/// What a screen reader hears of it: its name, when it is and what there is to tell of it.
pub(super) fn heard(view: &Calendar, drawn: &Drawn) -> String {
    let when = words::when(drawn.starts, drawn.ends, view.today);
    let told = drawn.line.iter().cloned();
    let who = (!drawn.who.is_empty()).then(|| view.all_named(&drawn.who, drawn.who.len()));
    let all = [drawn.title.clone(), when]
        .into_iter()
        .chain(told)
        .chain(who);
    all.collect::<Vec<String>>().join(", ")
}

/// Makes an element the button that opens a thing, with the menu of it.
pub(super) fn opens(
    id: String,
    element: Div,
    view: &Calendar,
    (drawn, day): (&Drawn, Day),
    look: Look,
    cx: &Context<Calendar>,
) -> Stateful<Div> {
    let (id, of) = (SharedString::from(id), drawn.of.clone());
    let on = On::Thing(of.clone(), day);
    let press =
        cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| view.opens(&of, day, cx));
    let element = element
        .id(id.clone())
        .role(Role::Button)
        .aria_label(heard(view, drawn))
        .when(!look.alone, |button| {
            button.tooltip(design::tip(drawn.title.clone(), *look.theme))
        })
        .focusable()
        .on_click(press);
    let element = here::offers(element, view, (on, id), look, cx);
    design::focus_shown(element, look.theme, |style| style)
}

/// [`opens`], for a row of a list.
pub(super) fn opens_row(
    id: String,
    row: Div,
    view: &Calendar,
    of: (&Drawn, Day),
    look: Look,
    cx: &Context<Calendar>,
) -> Stateful<Div> {
    let row = row.when(here::is_about(view, &of.0.of), |row| {
        row.bg(look.theme.hover)
    });
    design::pressed_row(opens(id, row, view, of, look, cx), look.ladder)
}
