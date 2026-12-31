//! The Account screen: a menu (Account, Notifications, My agents, and the ways to what another program's screen shows:
//! Approvals, Policies, Invites) at the left, or on top where the body is narrow, and the one pane it has open.
//! `render` reads the state and changes nothing; presses land in `actions.rs`.
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::Settings;
use crate::queries::Seat;
use crate::state::{Form, Section};
use crate::words;
use view::design::{Ladder, Orientation};

mod account;
pub(crate) mod keys;
pub(crate) mod name;
pub(crate) mod phone;
pub(crate) mod photo;
pub(crate) mod rings;
mod shared;
pub(crate) mod trust;

pub(crate) fn render(view: &Settings, ladder: &Ladder, cx: &mut Context<Settings>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let section = view.shown();
    let body = match section {
        Section::Account | Section::Approvals | Section::Policies | Section::Invites => {
            account::account(view, cx, &theme, ladder)
        }
        Section::Notifications => div()
            .mx(-design::space::BLOCK)
            .child(rings::pane(view, ladder, &theme))
            .into_any_element(),
        Section::Agents => account::agents_pane(view, cx, &theme, ladder),
    };
    let sheet = photo::sheet(view, cx, ladder, &theme)
        .or_else(|| name::sheet(view, cx, ladder, &theme))
        .or_else(|| keys::sheet(view, cx, ladder, &theme));
    let is_on_top = design::one_page(design::widths::COLUMN, cx);
    let screen = div()
        .id("settings")
        .relative()
        .flex()
        .when(is_on_top, |screen| screen.flex_col())
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(design::text::BODY)
        .child(nav(view, section, is_on_top, cx, &theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .children(led_nowhere(view, ladder, &theme, cx))
                .child(
                    div()
                        .id("settings/scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .px(design::space::BLOCK)
                        .py(design::space::BLOCK)
                        .child(
                            column("settings/pane")
                                .gap_0()
                                .child(
                                    design::heading("settings/title", section.label(), 1, &theme)
                                        .pb(design::space::LG),
                                )
                                .child(body),
                        ),
                ),
        )
        .children(sheet)
        .child(view.results.told(cx))
        .children(told_of_the_blocked(view, cx));
    trust::over(view, screen, cx, ladder, &theme)
}

pub(crate) fn led_nowhere(
    view: &Settings,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Settings>,
) -> Option<Div> {
    let route = view.nowhere.as_deref()?;
    let dismiss =
        cx.listener(|view: &mut Settings, _: &ClickEvent, _, cx| view.puts_nowhere_away(cx));
    Some(design::opens_nothing(route, ladder, theme, dismiss))
}

pub(crate) fn told_of_the_blocked(view: &Settings, cx: &App) -> Option<Stateful<Div>> {
    trust_view::told(view.governed.trust.as_ref()?, cx)
}

fn nav(
    view: &Settings,
    shown: Section,
    is_on_top: bool,
    cx: &mut Context<Settings>,
    theme: &Theme,
) -> Stateful<Div> {
    let theme = *theme;
    let sections = view.sections();
    let at = sections
        .iter()
        .position(|section| *section == shown)
        .unwrap_or_default();
    let picked = sections.clone();
    let nav = design::composite("settings/nav", Role::TabList, say!(settings))
        .orientation(match is_on_top {
            true => Orientation::Horizontal,
            false => Orientation::Vertical,
        })
        .active(at, sections.len())
        .wrap()
        .on_move(cx.processor(move |v: &mut Settings, index: usize, _, cx| {
            v.select_section(picked[index], cx)
        }));
    let items = nav.items();
    nav.build()
        .flex_none()
        .flex()
        .map(|nav| match is_on_top {
            true => nav.flex_wrap().py(design::space::SM).border_b_1(),
            false => nav
                .w(design::widths::COLUMN)
                .flex_col()
                .py(design::space::LG)
                .border_r_1(),
        })
        .gap(design::space::HAIR)
        .px(design::space::SM)
        .border_color(theme.border)
        .children(
            sections
                .into_iter()
                .enumerate()
                .map(move |(index, section)| {
                    let on = section == shown;
                    let tab = div()
                        .id(format!("settings/nav/{}", section.slug()))
                        .h(design::size::CONTROL)
                        .px(design::space::LG)
                        .flex()
                        .items_center()
                        .text_color(if on { theme.foreground } else { theme.muted })
                        .when(on, |item| item.bg(theme.surface_raised))
                        .when(!on, |item| {
                            item.hover(move |style| style.text_color(theme.foreground))
                        })
                        .aria_selected(on)
                        .child(section.label());
                    items.item(index, tab, Role::Tab)
                }),
        )
        .children(view.ways().into_iter().map(move |(section, link)| {
            div()
                .id(format!("settings/nav/{}", section.slug()))
                .role(Role::Link)
                .focusable()
                .h(design::size::CONTROL)
                .px(design::space::LG)
                .flex()
                .items_center()
                .text_color(theme.muted)
                .hover(move |style| style.text_color(theme.foreground))
                .on_click(move |_, _, cx| cx.host().open_link(&link))
                .child(section.label())
        }))
}

fn group(id: impl Into<String>, title: &str, count: Option<usize>, theme: &Theme) -> Stateful<Div> {
    let ladder = &design::POINTER;
    div()
        .id(id.into())
        .pt(design::space::XL)
        .pb(design::space::XS)
        .border_b_1()
        .border_color(theme.border)
        .role(Role::Heading)
        .aria_level(2)
        .child(design::section_bar(
            design::row_title(title.to_owned(), ladder, theme),
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .children(count.map(|count| count.to_string())),
        ))
}

fn column(id: impl Into<String>) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .w_full()
}

fn problem(key: &str, form: &Form, empty: &str, theme: &Theme) -> Option<Stateful<Div>> {
    let problem = form.problem()?;
    Some(refusal_line(key, &words::problem_text(problem, empty), theme).my(design::space::SM))
}

fn refusal_line(key: &str, sentence: &str, theme: &Theme) -> Stateful<Div> {
    design::alerted(div().id(format!("settings/{key}/refused")))
        .w_full()
        .text_type(design::text::SECONDARY)
        .text_color(theme.danger)
        .child(
            div()
                .id(format!("settings/{key}/why"))
                .w_full()
                .child(sentence.to_owned()),
        )
}

fn secondary(id: impl Into<String>, text: impl Into<String>, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id.into())
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(text.into())
}

fn field(id: &str, name: &str, hint: &str, form: &Form, theme: &Theme) -> Input {
    design::field_box(
        Input::new(id.to_owned(), &form.text, name.to_owned()),
        &design::POINTER,
        theme,
    )
    .w(design::widths::SIDE)
    .max_w_full()
    .required(true)
    .placeholder(hint.to_owned())
    .disabled(form.busy())
}

fn submit(
    id: &str,
    label: &'static str,
    busy_label: &'static str,
    busy: bool,
    kind: design::Kind,
    theme: &Theme,
    pressed: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    submits(id, [label, busy_label], busy, kind, theme, pressed).into_any_element()
}

fn submits<F>(
    id: &str,
    turns: [&'static str; 2],
    busy: bool,
    kind: design::Kind,
    theme: &Theme,
    pressed: F,
) -> design::Button<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let label = turns[usize::from(busy)];
    design::button(id.to_owned(), label, &design::POINTER, theme, pressed)
        .turns(turns)
        .kind(kind)
        .busy(busy)
}
