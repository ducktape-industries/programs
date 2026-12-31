//! What stands over the days: which of them they are and how they are looked at, whose they are,
//! and the question by which place's clock the reader goes.
use calendar_contract::List;
use view::design::{self, space};
use view::prelude::*;

use super::{Look, block};
use crate::held::Span;
use crate::offers::{Menu, Over};
use crate::{Calendar, words};

/// How many places are offered before the rest is asked for.
const PLACES: usize = 3;

pub(super) fn title(view: &Calendar, look: Look) -> String {
    let (first, last) = view.window();
    match view.span() {
        Span::Month if look.alone => words::short_month_and_year(view.day()),
        _ if look.alone => words::short_days(first, last),
        Span::Day => words::long_day(first, view.today),
        Span::Week => words::days(first, last),
        Span::Month => words::month_and_year(view.day()),
        Span::Plan => words::months(first, last),
    }
}

fn today(look: Look, cx: &Context<Calendar>) -> impl IntoElement + use<> {
    let goes = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
        view.looks_at(view.today, cx);
    });
    design::button("calendar-today", say!(today), look.ladder, look.theme, goes).small()
}

fn turn(ahead: bool, look: Look, cx: &Context<Calendar>) -> impl IntoElement + use<> {
    let (id, icon, words) = match ahead {
        true => ("calendar-ahead", "chevron-right", say!(later)),
        false => ("calendar-back", "chevron-left", say!(earlier)),
    };
    let turns = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
        view.turns(ahead, cx);
    });
    let icon = design::icon(icon, look.ladder.icon);
    design::icon_button(id, icon, words, look.ladder, look.theme, turns)
}

/// The same way to turn the days on every phone screen, even at the end of a long list.
pub(super) fn turns(look: Look, cx: &Context<Calendar>) -> impl IntoElement + use<> {
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .gap(space::SM)
        .child(turn(false, look, cx))
        .child(today(look, cx))
        .child(turn(true, look, cx))
}

pub(super) fn head(
    view: &Calendar,
    look: Look,
    cx: &Context<Calendar>,
) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let spans = [
        (Span::Day, "calendar-by-day", say!(day)),
        (Span::Week, "calendar-by-week", say!(week)),
        (Span::Month, "calendar-by-month", say!(month)),
        (Span::Plan, "calendar-by-plan", say!(plan)),
    ];
    let picked = spans.iter().position(|(span, ..)| *span == view.span());
    let choices = spans.map(|(_, id, words)| (ElementId::Name(id.into()), words.into()));
    let picks = cx.processor(move |view: &mut Calendar, at: usize, _, cx| {
        view.shows_span(spans[at].0, cx);
    });
    let spans = design::segmented(
        "calendar-spans",
        say!(how_the_days_are_shown),
        ladder,
        theme,
        picked,
        choices,
        picks,
    );
    let new = view.may_write().then(|| {
        let makes = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.makes(None, cx));
        design::button("calendar-new", say!(new_event), ladder, theme, makes)
            .kind(design::Kind::Primary)
            .small()
    });
    let title = design::heading("calendar-title", title(view, look), 1, theme);
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(space::SM)
        .min_h(ladder.header)
        .py(space::SM)
        .px(space::MD)
        .child(today(look, cx))
        .child(
            div()
                .flex()
                .items_center()
                .child(turn(false, look, cx))
                .child(turn(true, look, cx)),
        )
        .child(design::beside(div().child(title)).flex_1())
        .child(div().flex_none().child(spans))
        .children(new)
}

/// On a phone: how the days are looked at, and a new event.
pub(super) fn actions(view: &Calendar, look: Look, cx: &Context<Calendar>) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let words = match view.span() {
        Span::Day | Span::Week => say!(week),
        Span::Month => say!(month),
        Span::Plan => say!(plan),
    };
    let opens = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
        view.opens_menu(Menu::Days, cx);
    });
    let spans = design::button("calendar-spans", words, ladder, theme, opens)
        .kind(design::Kind::Quiet)
        .drops(view.has_open(Menu::Days))
        .small();
    let mut actions = vec![spans.into_any_element()];
    if view.may_write() {
        let makes = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.makes(None, cx));
        let plus = design::icon("plus", ladder.icon);
        let new = design::icon_button("calendar-new", plus, say!(new_event), ladder, theme, makes);
        actions.push(new.into_any_element());
    }
    actions
}

/// Everybody whose days these are, and the lists of other apps that stand among them. A press on
/// somebody shows theirs alone.
pub(super) fn whose(
    view: &Calendar,
    look: Look,
    cx: &Context<Calendar>,
) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let whom = view
        .kept
        .as_ref()
        .map(|kept| kept.whom.clone())
        .unwrap_or_default();
    let stand = whom.stand(&view.only, &view.everybody, view.account);
    let people = stand.into_iter().map(|account| {
        let presses = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.only.presses(account);
            view.read_days(cx);
            cx.notify();
        });
        let face = block::face(view, account, look).into_any_element();
        let id = format!("calendar-whose-{account}");
        let is_on = view.only.is_on(account);
        chip(id, face, view.named(account), is_on, look, presses)
    });
    let people: Vec<AnyElement> = people.collect();
    let is_everybodys = |list: &&List| list.shown.is_some() & !list.is_somebodys;
    let lists = view.lists().iter().filter(is_everybodys).map(|list| {
        let address = list.address.clone();
        let turns = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.keeps(|kept| kept.whom.turns_list(&address), cx);
            view.read_days(cx);
            cx.notify();
        });
        let icon = design::icon(&view.icon_of(&list.address), ladder.icon_row);
        let icon = icon.text_color(theme.muted).into_any_element();
        let id = format!("calendar-list-{}", list.address);
        chip(
            id,
            icon,
            list.name.clone(),
            whom.is_list_on(list),
            look,
            turns,
        )
    });
    let lists: Vec<AnyElement> = lists.collect();
    let more = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
        view.over = Some(Over::Whose(TextField::default()));
        cx.notify();
    });
    let more = design::button(
        "calendar-whose",
        say!(what_stands_here),
        ladder,
        theme,
        more,
    )
    .kind(design::Kind::Quiet)
    .small();
    let strip = div()
        .id("calendar-choices")
        .min_w_0()
        .flex_1()
        .flex()
        .items_center()
        .gap(space::XS)
        .overflow_x_scroll()
        .pb(design::bar_room(ladder.touch))
        .children(people)
        .children(lists);
    div()
        .id("calendar-whose-all")
        .role(Role::Group)
        .aria_label(say!(whose_days))
        .flex_none()
        .flex()
        .items_start()
        .gap(space::XS)
        .px(space::MD)
        .child(strip)
        .child(div().flex_none().child(more))
}

fn chip(
    id: String,
    lead: AnyElement,
    name: String,
    is_on: bool,
    look: Look,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let hover = theme.hover;
    let chip = div()
        .id(SharedString::from(id))
        .role(Role::Button)
        .aria_label(name.clone())
        .aria_toggled(is_on.into())
        .focusable()
        .on_click(press)
        .tooltip(design::tip(name.clone(), *theme))
        .flex_none()
        .flex()
        .items_center()
        .gap(space::XS)
        .h(design::rem(26.))
        .max_w(design::rem(220.))
        .px(space::XS)
        .pr(space::SM)
        .text_type(ladder.secondary)
        .bg(if is_on {
            theme.surface_raised
        } else {
            theme.background
        })
        .hover(move |style| style.bg(hover))
        .when(!is_on, |chip| chip.opacity(0.5))
        .child(lead)
        .child(div().min_w_0().truncate().child(name));
    let chip = design::focus_shown(chip, theme, |style| style);
    design::pressed(chip, ladder).into_any_element()
}

/// Which place's clock the reader goes by, asked once, since an app only says how far a clock is
/// from UTC, and places alike today part in half a year.
pub(super) fn which_clock(
    view: &Calendar,
    look: Look,
    cx: &Context<Calendar>,
) -> Option<impl IntoElement + use<>> {
    let Look { ladder, theme, .. } = look;
    if !view.asks_which_clock() {
        return None;
    }
    let places = view
        .clocks
        .alike()
        .iter()
        .take(PLACES)
        .cloned()
        .map(|zone| {
            let id = SharedString::from(format!("calendar-goes-by-{zone}"));
            let place = words::place(&zone);
            let picks = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
                view.goes_by(zone.clone(), cx);
            });
            design::button(id, place, ladder, theme, picks).small()
        });
    let places: Vec<_> = places.collect();
    let is_all = view.clocks.alike().len() <= PLACES;
    let other = (!is_all).then(|| {
        let asks =
            cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.asks_the_clock(cx));
        design::button(
            "calendar-goes-by-other",
            say!(another_place),
            ladder,
            theme,
            asks,
        )
        .kind(design::Kind::Quiet)
        .small()
    });
    Some(
        div()
            .id("calendar-which-clock")
            .role(Role::Group)
            .aria_label(say!(which_clock))
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::SM)
            .px(space::MD)
            .py(space::SM)
            .bg(theme.surface)
            .border_t_1()
            .border_color(theme.border)
            .child(div().child(say!(which_clock)))
            .children(places)
            .children(other),
    )
}

/// Which lists these days are missing something of, and why.
pub(super) fn missing(view: &Calendar, look: Look) -> Option<impl IntoElement + use<>> {
    let silent = view.held.silent();
    let lines = silent.iter().map(|one| {
        let name = view.list_name(&one.list);
        let name = name.unwrap_or_else(|| one.list.clone());
        design::quiet(
            say!(not_all_of_it_is_here, name, why = one.why.clone()),
            look.theme,
        )
    });
    let lines: Vec<_> = lines.collect();
    (!lines.is_empty()).then(|| {
        div()
            .id("calendar-missing")
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .flex_none()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .px(space::MD)
            .pb(space::SM)
            .children(lines)
    })
}
