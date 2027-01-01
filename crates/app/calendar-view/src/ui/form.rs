//! The form of an event, as a sheet over the days or a page of its own on a phone. What there is to
//! choose from unfolds under its field.
use view::design::{self, space};
use view::prelude::*;
use view::wire::TextChange;

use super::over::{Asks, problem};
use super::{Look, block, picks};
use crate::Calendar;
use crate::days::Day;
use crate::form::{AtThatTime, Form, Part, TITLE, is_agent, work_field};
use crate::words::{self, Last, REPEATS, Repeats};

pub(super) const SHEET: &str = "calendar-form";

/// What floats over the corner of a page under a finger, with room around it.
const FLOATS_H: f64 = 88.;
/// How many of those who were looked for are offered.
const FOUND: usize = 6;

/// Does something to the form that is open, and asks again what hangs on it.
fn changes<E: 'static>(
    cx: &Context<Calendar>,
    change: impl Fn(&mut Form, &E) + 'static,
) -> impl Fn(&E, &mut Window, &mut App) + 'static {
    cx.listener(move |view: &mut Calendar, event: &E, _, cx| {
        if let Some(form) = &mut view.form {
            change(form, event);
        }
        view.the_form_moved(cx);
    })
}

fn title(form: &Form) -> &'static str {
    match form.is_new() {
        true => say!(new_event),
        false => say!(change_event),
    }
}

pub(super) fn sheet(
    view: &Calendar,
    form: &Form,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let asks = Asks {
        id: SHEET,
        title: title(form).to_owned(),
        stays: None,
        body: body(view, form, look, cx),
        foot: Some(verbs(form, look, cx)),
    };
    asks.drawn(look, cx)
}

pub(super) fn page(view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Some(form) = &view.form else {
        return div().into_any_element();
    };
    let back = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.step_back(cx));
    let nav = design::Nav::back(view.route.depth() + 1, back);
    let body = div()
        .id("calendar-form-body")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(space::MD)
        .p(space::MD)
        // the last line can be scrolled clear of the button that floats over every page
        .when(look.ladder.touch, |body| body.pb(design::rem(FLOATS_H)))
        .children(body(view, form, look, cx));
    let foot = div()
        .flex_none()
        .px(space::MD)
        .py(space::SM)
        .border_t_1()
        .border_color(look.theme.border)
        .child(verbs(form, look, cx));
    let body = div().size_full().flex().flex_col().child(body).child(foot);
    design::page("calendar-page", title(form), nav, look.ladder, look.theme)
        .child(div().flex_1().min_h_0().w_full().child(body))
        .into_any_element()
}

fn verbs(form: &Form, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let cancel = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.step_back(cx));
    let sends = cx.listener(|view: &mut Calendar, _: &ClickEvent, window, cx| {
        view.sends_the_form(window, cx);
    });
    let cancel = design::button("calendar-form-cancel", say!(cancel), ladder, theme, cancel)
        .kind(design::Kind::Quiet);
    let sends = design::button("calendar-form-save", say!(save), ladder, theme, sends)
        .kind(design::Kind::Primary)
        .busy(form.out.is_some())
        .enabled(form.takes_a_save());
    // what is wrong stands by the press that found it, wherever the fields are scrolled to
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .children(form.refused.clone().map(|why| problem(why, look)))
        .child(design::form_verbs(cancel, sends))
        .into_any_element()
}

/// A field with its name before it, over it on a phone.
fn named(name: impl Into<SharedString>, field: impl IntoElement, look: Look) -> AnyElement {
    let name = name.into();
    let has_a_name = !name.is_empty();
    let name = div()
        .text_type(look.ladder.secondary)
        .text_color(look.theme.muted)
        .child(name);
    let field = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(field);
    let row = div().flex();
    let row = match look.alone {
        true => row
            .flex_col()
            .gap(space::XXS)
            .children(has_a_name.then_some(name)),
        false => row.gap(space::SM).child(
            name.flex_none()
                .w(design::rem(96.))
                .whitespace_normal()
                .pt(space::XS),
        ),
    };
    row.child(field).into_any_element()
}

fn body(view: &Calendar, form: &Form, look: Look, cx: &Context<Calendar>) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    if form.is_coming() {
        let coming = design::coming("calendar-form-coming", say!(reading_it), ladder, theme);
        return vec![coming.said(3).build().into_any_element()];
    }
    let changed = changes(cx, |form, _: &TextChange| form.refused = None);
    let sends = cx.listener(|view: &mut Calendar, _: &(), window, cx| {
        view.sends_the_form(window, cx);
    });
    let name = Input::new(TITLE, &form.title, say!(what_it_is_called))
        .placeholder(say!(what_it_is_called))
        .on_change(changed)
        .on_submit(sends);
    let name = design::field(name, ladder, theme).into_any_element();
    let mut body = Vec::new();
    if form.changes_a_series() {
        let scope = match form.is_beside {
            true => say!(edit_one_time),
            false => say!(edit_from_here),
        };
        body.push(
            div()
                .whitespace_normal()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(scope)
                .into_any_element(),
        );
    }
    body.push(name);
    body.push(named(say!(when), when(view, form, look, cx), look));
    body.push(named(say!(who), who(view, form, look, cx), look));
    body.extend(busy(view, look, cx));
    body.extend(private(view, form, look, cx));
    body.extend(form.work.iter().map(|(agent, does)| {
        let name = view.named(*agent);
        let changed = changes(cx, |form, _: &TextChange| form.refused = None);
        let id = work_field(*agent);
        let hint = say!(what_does_it_do, name = name.clone());
        let input = Textarea::new(id, does, hint.clone())
            .placeholder(hint)
            .on_change(changed);
        named(name, design::field(input, ladder, theme), look)
    }));
    if form.after.is_empty() & !form.is_beside {
        body.push(named(say!(repeats), repeats(view, form, look, cx), look));
    }
    let place = plain(
        "calendar-form-place",
        &form.place,
        say!(where_hint),
        look,
        cx,
    );
    body.push(named(say!(where_it_is), place, look));
    body.push(named(
        say!(what_its_about),
        about(view, form, look, cx),
        look,
    ));
    if form.is_work() {
        let words = design::quiet(say!(work_has_no_end), theme);
        body.push(words.into_any_element());
    }
    body
}

/// Whether it has to be done by that day, beside whether it takes the whole of it.
fn due(form: &Form, look: Look, cx: &Context<Calendar>) -> impl IntoElement + use<> {
    let toggles = changes(cx, |form, _: &ClickEvent| form.takes_due(!form.is_due));
    // something due has no agent at work in it: that work is an event before it
    let may_be_due = form.work.is_empty();
    design::checkbox(
        "calendar-form-due",
        say!(has_to_be_done_by_then),
        form.is_due,
        may_be_due,
        look.ladder,
        look.theme,
        toggles,
    )
}

/// Who reads what it is, under those who are in it.
fn private(view: &Calendar, form: &Form, look: Look, cx: &Context<Calendar>) -> Option<AnyElement> {
    if !(form.is_new() & view.has_private_events()) {
        return None;
    }
    let toggles = changes(cx, |form, _: &ClickEvent| {
        form.takes_private(!form.is_private)
    });
    // an agent opens nothing encrypted
    let may_be_private = form.work.is_empty();
    let private = design::checkbox(
        "calendar-form-private",
        say!(only_its_people_read_what_it_is),
        form.is_private,
        may_be_private,
        look.ladder,
        look.theme,
        toggles,
    );
    let told = form
        .is_private
        .then(|| design::quiet(say!(others_see_who_is_busy), look.theme));
    let both = div().flex().flex_col().gap(space::XS);
    let both = both.child(div().flex().child(private)).children(told);
    Some(named("", both, look))
}

fn plain(
    id: &'static str,
    text: &TextField,
    hint: &'static str,
    look: Look,
    cx: &Context<Calendar>,
) -> impl IntoElement + use<> {
    let changed = changes(cx, |form, _: &TextChange| form.refused = None);
    let input = Input::new(id, text, hint)
        .placeholder(hint)
        .on_change(changed);
    design::field(input, look.ladder, look.theme)
}

/// A field that is pressed to unfold what can be chosen for it.
fn unfolds(
    id: &'static str,
    words: String,
    part: Part,
    form: &Form,
    look: Look,
    cx: &Context<Calendar>,
) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let is_open = form.opens == Some(part);
    let toggles = changes(cx, move |form, _: &ClickEvent| {
        form.opens = Some(part).filter(|_| !is_open);
        form.month = match part {
            Part::LastDay => form.ends.day,
            Part::Until => match form.last {
                Some(Last::Day(day)) => day,
                _ => form.starts.day,
            },
            _ => form.starts.day,
        };
    });
    let hover = theme.hover;
    let icon = if is_open {
        "chevron-up"
    } else {
        "chevron-down"
    };
    let whole = form.is_whole_days() & matches!(part, Part::Starts | Part::LastDay);
    let field = div()
        .id(id)
        .role(Role::ComboBox)
        .aria_label(words.clone())
        .aria_expanded(is_open)
        .focusable()
        .on_click(toggles)
        .map(|field| match whole {
            true => field.flex_none().w_full(),
            false => field.flex_1().min_w(design::rem(140.)),
        })
        .min_h(ladder.control)
        .flex()
        .items_center()
        .gap(space::SM)
        .px(space::SM)
        .py(space::XXS)
        .border_1()
        .border_color(theme.border_strong)
        .hover(move |style| style.bg(hover))
        .child(div().flex_1().min_w_0().whitespace_normal().child(words))
        .child(design::icon(icon, ladder.icon_row).text_color(theme.muted));
    let field = design::focus_shown(field, theme, |style| style);
    design::pressed(field, ladder)
}

fn days(
    form: &Form,
    (id, label, picked, least): (&'static str, &'static str, Option<Day>, Option<Day>),
    takes: picks::Takes,
    view: &Calendar,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let days = picks::Days {
        id,
        label,
        shown: form.month,
        picked,
        least,
        by_week: false,
        takes,
        turns: |view, day, cx| {
            if let Some(form) = &mut view.form {
                form.month = day;
            }
            cx.notify();
        },
    };
    days.drawn(view, look, cx)
}

fn when(view: &Calendar, form: &Form, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let day = words::long_day(form.starts.day, view.today);
    let day = unfolds("calendar-form-day", day, Part::Starts, form, look, cx);
    let is_whole = form.is_whole_days();
    let clock = |id: &'static str, text: &TextField, hint: &'static str, is_end: bool| {
        let changed = changes(cx, move |form, _: &TextChange| match is_end {
            true => form.takes_the_end(),
            false => form.takes_the_start(),
        });
        let input = Input::new(id, text, hint)
            .placeholder(hint)
            .autocorrect(false)
            .on_change(changed);
        let field = design::field(input, ladder, theme);
        div().flex_none().w(design::rem(112.)).child(field)
    };
    let from =
        (!is_whole).then(|| clock("calendar-form-from", &form.from, say!(at_what_time), false));
    let until = (!is_whole & form.has_an_end())
        .then(|| clock("calendar-form-until", &form.until, say!(until), true));
    let last = (is_whole & form.has_an_end()).then(|| {
        let day = words::long_day(form.ends.day, view.today);
        unfolds(
            "calendar-form-last",
            say!(through_day, day),
            Part::LastDay,
            form,
            look,
            cx,
        )
    });
    let clocks = from.map(|from| {
        let separator = until
            .as_ref()
            .map(|_| div().text_color(theme.muted).child(as_is!("–")));
        div()
            .flex()
            .items_center()
            .gap(space::SM)
            .child(from)
            .children(separator)
            .children(until)
    });
    let line = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .child(day)
        .children(clocks)
        .children(last);
    let picks = match form.opens {
        Some(Part::Starts) => {
            let of = (
                "calendar-form-days",
                say!(which_day),
                Some(form.starts.day),
                None,
            );
            let takes: picks::Takes = |view, day, cx| {
                if let Some(form) = &mut view.form {
                    form.takes_the_day(day);
                    form.opens = None;
                }
                view.the_form_moved(cx);
            };
            Some(days(form, of, takes, view, look, cx))
        }
        Some(Part::LastDay) => {
            let first = Some(form.starts.day);
            let of = (
                "calendar-form-lasts",
                say!(which_day_is_the_last),
                Some(form.ends.day),
                first,
            );
            let takes: picks::Takes = |view, day, cx| {
                if let Some(form) = &mut view.form {
                    form.takes_the_last_day(day);
                    form.opens = None;
                }
                view.the_form_moved(cx);
            };
            Some(days(form, of, takes, view, look, cx))
        }
        _ => None,
    };
    let toggles = changes(cx, move |form, _: &ClickEvent| {
        form.takes_whole_days(!is_whole)
    });
    let whole = say!(whole_day);
    let whole = design::checkbox(
        "calendar-form-whole",
        whole,
        is_whole,
        true,
        ladder,
        theme,
        toggles,
    );
    let place = words::place(&form.zone);
    let zone = match form.is_new() {
        true => view.names_the_clock().then(|| {
            let asks =
                cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.asks_the_clock(cx));
            let words = say!(clock_of, place);
            let button = design::button("calendar-form-clock", words, ladder, theme, asks);
            let button = button.kind(design::Kind::Quiet).small().flush();
            div().flex().child(button).into_any_element()
        }),
        false => (Some(form.zone.as_str()) != view.zone())
            .then(|| design::quiet(say!(by_the_clock_of, place), theme).into_any_element()),
    };
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(line)
        .children(picks)
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(space::MD)
                .child(whole)
                .child(due(form, look, cx)),
        )
        .children(zone)
        .into_any_element()
}

fn who(view: &Calendar, form: &Form, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let agents = form.work.iter().map(|(agent, _)| *agent);
    let chips = form.people.iter().copied().chain(agents).map(|account| {
        let name = view.named(account);
        let lets_go = changes(cx, move |form, _: &ClickEvent| form.lets_go(account));
        let cross = design::icon("x", ladder.icon_row);
        let id = SharedString::from(format!("calendar-form-out-{account}"));
        let label = say!(take_name_out, name = name.clone());
        let cross = design::icon_button(id, cross, label, ladder, theme, lets_go);
        let cross = form.may_go(account).then_some(cross);
        div()
            .flex()
            .items_center()
            .gap(space::XS)
            .min_h(ladder.control)
            .px(space::XS)
            .bg(theme.surface_raised)
            .child(block::face(view, account, look))
            .child(
                div()
                    .max_w(design::rem(160.))
                    .whitespace_normal()
                    .child(name),
            )
            .children(cross)
    });
    let chips: Vec<_> = chips.collect();
    let changed = changes(cx, |form, _: &TextChange| form.refused = None);
    let input = Input::new("calendar-form-who", &form.who, say!(add_somebody))
        .placeholder(say!(add_somebody))
        .autocorrect(false)
        .on_change(changed);
    let input = design::field(input, ladder, theme).lead("plus");
    let found = view
        .finds(&form.who)
        .into_iter()
        .filter(|known| !is_agent(known) | form.takes_agents());
    let found = found.take(FOUND).map(|known| {
        let (account, is_agent) = (known.number, is_agent(known));
        let brings = cx.listener(move |view: &mut Calendar, _: &ClickEvent, window, cx| {
            if let Some(form) = &mut view.form {
                form.brings(account, is_agent);
            }
            if is_agent {
                // it comes to do something, which is asked at once
                window.focus(work_field(account));
            }
            view.the_form_moved(cx);
        });
        let id = SharedString::from(format!("calendar-form-brings-{account}"));
        let hover = theme.hover;
        let row = div()
            .id(id)
            .role(Role::Button)
            .aria_label(view.named(account))
            .focusable()
            .on_click(brings)
            .min_h(ladder.hit)
            .flex()
            .items_center()
            .gap(space::SM)
            .px(space::SM)
            .hover(move |style| style.bg(hover))
            .child(block::face(view, account, look))
            .child(design::beside(div().child(view.named(account))));
        design::pressed_row(design::focus_shown(row, theme, |style| style), ladder)
    });
    let found: Vec<_> = found.collect();
    let nobody = (found.is_empty() & !form.who.is_blank() & !view.people.is_loading())
        .then(|| design::quiet(say!(nobody_by_that_name), theme));
    let has_chips = !chips.is_empty();
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .when(has_chips, |who| {
            who.child(div().flex().flex_wrap().gap(space::XS).children(chips))
        })
        .child(input)
        .children(found)
        .children(nobody)
        .into_any_element()
}

/// Who has something else then, and the next time all of them are free, to be taken with a press. Where
/// nobody has, that is said too: whoever brings others wonders.
fn busy(view: &Calendar, look: Look, cx: &Context<Calendar>) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let AtThatTime { busy, free, others } = view.who_is_busy()?;
    if busy.is_empty() {
        let icon = design::icon("check", ladder.icon_row).text_color(theme.muted);
        let names = view.all_named(&others, others.len());
        let words = say!(are_free_then, names, n = others.len() as u64);
        let words = design::quiet(words, theme);
        let said = div()
            .id("calendar-form-all-free")
            .flex()
            .items_center()
            .gap(space::XS)
            .child(icon)
            .child(design::beside(words));
        return (!others.is_empty()).then(|| named("", said, look));
    }
    let lines = busy.into_iter().map(|(account, what)| {
        let name = view.named(account);
        let is_the_reader = view.account == Some(account);
        div().child(match (is_the_reader, what.is_empty()) {
            (true, true) => say!(you_are_busy_then).to_owned(),
            (true, false) => say!(you_are_at_something, what),
            (false, true) => say!(is_busy_then, name),
            (false, false) => say!(is_at_something, name, what),
        })
    });
    let lines: Vec<_> = lines.collect();
    let moves = free.map(|free| {
        let takes = changes(cx, move |form, _: &ClickEvent| form.takes_the_time(free));
        let words = say!(
            move_to_when_all_are_free,
            when = words::at(free, view.today)
        );
        design::button("calendar-form-free", words, ladder, theme, takes)
            .kind(design::Kind::Quiet)
            .small()
            .flush()
    });
    let said = div()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .p(space::SM)
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .text_type(ladder.secondary)
        .children(lines)
        .children(moves.map(|moves| div().flex().child(moves)));
    Some(named("", said, look))
}

fn repeats(view: &Calendar, form: &Form, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let day = form.starts.day;
    let often = match &form.rule {
        Some(rule) => words::often(rule, day, view.today),
        None => form.repeats.said(day),
    };
    let often = unfolds(
        "calendar-form-repeats",
        often,
        Part::Repeats,
        form,
        look,
        cx,
    );
    let is_again = (form.repeats != Repeats::Never) & form.rule.is_none();
    let until = is_again.then(|| {
        let words = match form.last {
            Some(last) => last.said(view.today),
            None => say!(until_never).to_owned(),
        };
        unfolds(
            "calendar-form-until-day",
            words,
            Part::Until,
            form,
            look,
            cx,
        )
    });
    let line = div()
        .flex()
        .flex_wrap()
        .gap(space::SM)
        .child(often)
        .children(until);
    let choices = match form.opens {
        Some(Part::Repeats) => {
            let rows = REPEATS.into_iter().map(|repeats| {
                let picks = changes(cx, move |form, _: &ClickEvent| form.takes_the_rule(repeats));
                let id = SharedString::from(format!("calendar-form-{repeats:?}"));
                let is_picked = (form.repeats == repeats) & form.rule.is_none();
                design::sheet_row(id, repeats.said(day), ladder, theme, picks).picked(is_picked)
            });
            let rows: Vec<_> = rows.collect();
            let group = div()
                .id("calendar-form-rules")
                .role(Role::RadioGroup)
                .aria_label(say!(repeats))
                .flex()
                .flex_col()
                .children(rows);
            Some(group.into_any_element())
        }
        Some(Part::Until) => {
            let first = Some(day);
            let picked = match form.last {
                Some(Last::Day(last)) => Some(last),
                _ => None,
            };
            let of = ("calendar-form-until-days", say!(until), picked, first);
            let takes: picks::Takes = |view, day, cx| {
                if let Some(form) = &mut view.form {
                    form.last = Some(Last::Day(day));
                    form.opens = None;
                }
                view.the_form_moved(cx);
            };
            let days = days(form, of, takes, view, look, cx);
            let never = changes(cx, |form, _: &ClickEvent| {
                form.last = None;
                form.opens = None;
            });
            let words = say!(until_never);
            let never = design::button("calendar-form-no-end", words, ladder, theme, never)
                .kind(design::Kind::Quiet)
                .small()
                .flush();
            let all = div().flex().flex_col().gap(space::SM).child(days);
            Some(all.child(div().flex().child(never)).into_any_element())
        }
        _ => None,
    };
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(line)
        .children(choices)
        .into_any_element()
}

/// What it says in words, what it holds, and what it comes after.
fn about(view: &Calendar, form: &Form, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let changed = changes(cx, |form, _: &TextChange| form.refused = None);
    let words = Textarea::new("calendar-form-about", &form.about, say!(about_hint))
        .placeholder(say!(about_hint))
        .on_change(changed);
    let words = design::field(words, ladder, theme);
    let held =
        |id: String, icon: &str, name: String, drops: AnyElement, picks: Option<AnyElement>| {
            div()
                .id(SharedString::from(id))
                .min_h(ladder.hit)
                .flex()
                .items_center()
                .gap(space::SM)
                .child(design::icon(icon, ladder.icon_row).text_color(theme.muted))
                .child(design::beside(div().whitespace_normal().child(name)).flex_1())
                .children(picks)
                .child(drops)
        };
    let cross = || design::icon("x", ladder.icon_row);
    let links = form.with.iter().chain(
        form.links
            .iter()
            .filter(|link| Some(*link) != form.with.as_ref()),
    );
    let links = links.map(|link| {
        let (icon, name) = view.shows_link(link);
        let dropped = link.clone();
        let drops = changes(cx, move |form, _: &ClickEvent| form.drops(&dropped));
        let label = say!(take_name_out, name = name.clone());
        let id = SharedString::from(format!("calendar-form-drops-{link}"));
        let drops = design::icon_button(id, cross(), label, ladder, theme, drops);
        // of several things, the one with whose end it is over
        let picks = (form.is_due & calendar_contract::is_link(link)).then(|| {
            let is_with = form.with.as_ref() == Some(link);
            let picked = link.clone();
            let picks = changes(cx, move |form, _: &ClickEvent| {
                form.with = Some(picked.clone()).filter(|_| !is_with);
                if !form.links.contains(&picked) {
                    form.links.push(picked.clone());
                }
            });
            let id = SharedString::from(format!("calendar-form-with-{link}"));
            let words = say!(this_has_to_be_done);
            design::checkbox(id, words, is_with, true, ladder, theme, picks).into_any_element()
        });
        let id = format!("calendar-form-holds-{link}");
        held(id, &icon, name, drops.into_any_element(), picks)
    });
    let links: Vec<_> = links.collect();
    let after = form.after.iter().map(|(event, title)| {
        let event = *event;
        let drops = changes(cx, move |form, _: &ClickEvent| {
            form.after.retain(|(one, _)| *one != event);
        });
        let name = say!(comes_after, name = title.clone());
        let label = say!(take_name_out, name = title.clone());
        let id = SharedString::from(format!("calendar-form-not-after-{event}"));
        let drops = design::icon_button(id, cross(), label, ladder, theme, drops);
        let id = format!("calendar-form-after-{event}");
        held(
            id,
            "corner-down-right",
            name,
            drops.into_any_element(),
            None,
        )
    });
    let after: Vec<_> = after.collect();
    let changed = changes(cx, |form, _: &TextChange| form.refused = None);
    let adds = cx.listener(|view: &mut Calendar, _: &(), _, cx| view.adds_to_the_form(cx));
    let adds = Input::new("calendar-form-adds", &form.adds, say!(paste_a_link_to_add))
        .placeholder(say!(paste_a_link_to_add))
        .autocorrect(false)
        .on_change(changed)
        .on_submit(adds);
    let adds = design::field(adds, ladder, theme).lead("plus");
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(words)
        .children(links)
        .children(after)
        .child(adds)
        .into_any_element()
}
