//! New change, or Edit change #n (Expo
//! `app/(tabs)/forge/[repo]/changes/new.tsx`, board 72): its source and
//! target with how they compare, the title, the body, the reviewers; Open
//! (or Save) in the title row. The source and target are picked on the
//! ref sheet (`RefSheet` "Source" / "Target"); an edit keeps its own.
//!
//! Reads the change form and the comparison of its endpoints; writes the
//! form, and opens or saves the change (`submit_change`).
use view::Rems;
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, wire};

use super::parts;
use crate::Forge;
use crate::id;
use crate::select::Standing;
use crate::state::{ChangeForm, Menu, Scope, Sheet, change_key};
use crate::ui::to_come;
use crate::words::{self, ref_label};

const CHIP_CROSS: Rems = design::rem(14.);

pub(super) fn render(
    forge: &Forge,
    form: &ChangeForm,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let (title, verb, scope) = match form.edit {
        Some(n) => {
            let scope = Scope::Change(change_key(&form.repo, n));
            (words::edit_change(n), say!(save), scope)
        }
        None => {
            let scope = Scope::Changes(form.repo.clone());
            (say!(new_change).to_owned(), say!(open), scope)
        }
    };
    let back = cx.listener(|forge, _: &ClickEvent, _, cx| forge.cancel_change(cx));
    let body = div()
        .id(id("forge-change-form"))
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(design::space::XL)
        .p(design::space::BLOCK)
        .child(endpoints(forge, form, cx, ladder, theme))
        .child(title_field(forge, form, cx, ladder, theme))
        .child(body_field(forge, form, ladder, theme))
        .child(reviewers(forge, form, cx, ladder, theme));
    design::page(
        "forge-page-change-form",
        title,
        Nav::back(forge.nav().depth() + 1, back),
        ladder,
        theme,
    )
    .caption(form.repo.clone())
    .trailing(send(verb, ready(forge, form, &scope), cx, ladder, theme))
    .children(parts::notices(forge, cx, ladder, theme))
    .children(parts::pending(forge, &scope, cx, ladder, theme))
    .child(body)
    .into_any_element()
}

fn ready(forge: &Forge, form: &ChangeForm, scope: &Scope) -> bool {
    !forge.busy(scope) && (form.edit.is_some() || !form.from.is_empty())
}

fn send(
    verb: &'static str,
    ready: bool,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let submit = cx.listener(|forge, _: &ClickEvent, _, cx| forge.submit_change(cx));
    let words = div()
        .id(id("forge-change-send"))
        .h(ladder.hit)
        .flex()
        .flex_none()
        .items_center()
        .px(design::space::SM)
        .font_weight(FontWeight::MEDIUM)
        .text_color(if ready { theme.foreground } else { theme.faint })
        .role(Role::Button)
        .child(verb);
    match ready {
        true => design::pressed(words, ladder).focusable().on_click(submit),
        false => words.aria_disabled(true),
    }
}

fn endpoints(
    forge: &Forge,
    form: &ChangeForm,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let source = match form.from.is_empty() {
        true => say!(pick_source).to_owned(),
        false => ref_label(&form.from),
    };
    let editing = form.edit.is_some();
    let picker = |menu: Menu, what: &str, label: String| {
        let open = cx.listener(move |forge, event: &ClickEvent, window, cx| {
            forge.open_dropdown(menu, event, window, cx)
        });
        parts::small_button(id(menu.key()), label, "git-branch", ladder, theme, open)
            .picks(what)
            .enabled(!editing)
    };
    let pair = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::LG)
        .child(picker(Menu::Source, say!(source), source))
        .child(design::icon("arrow-right", ladder.icon_row).text_color(theme.muted))
        .child(picker(Menu::Target, say!(target), ref_label(&form.into)));
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .child(parts::caption(say!(source_target), ladder, theme))
        .child(pair)
        .children(comparison(forge, ladder, theme))
}

fn comparison(forge: &Forge, ladder: &Ladder, theme: &Theme) -> Option<Div> {
    Some(match forge.form_standing()? {
        Standing::Said(said) => parts::caption(said, ladder, theme),
        Standing::Comparing => {
            let line = to_come::standing(to_come::NEW_CHANGE, ladder.secondary, theme);
            parts::caption(line, ladder, theme)
        }
    })
}

fn title_field(
    forge: &Forge,
    form: &ChangeForm,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let typed = cx.listener(|forge, _: &wire::TextChange, _, cx| {
        if let Some(form) = forge.change_form_mut() {
            form.error.clear();
        }
        cx.notify();
    });
    let input = Input::new(id("forge-change-title"), &form.title, say!(title))
        .placeholder(say!(what_this_change_does))
        .disabled(forge.sending(form.sent))
        .on_change(typed);
    design::field(input, ladder, theme)
        .label(say!(title))
        .when(!form.error.is_empty(), |field| {
            field.problem(form.error.clone())
        })
}

fn body_field(
    forge: &Forge,
    form: &ChangeForm,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let field = Textarea::new(id("forge-change-body"), &form.body, say!(body))
        .placeholder(say!(why_it_changes))
        .disabled(forge.sending(form.sent));
    design::field(field, ladder, theme).label(say!(body))
}

fn reviewers(
    forge: &Forge,
    form: &ChangeForm,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let chips = form.reviewers.iter().map(|who| {
        let name = forge.principal_name(who);
        let gone = who.clone();
        let remove = cx.listener(move |forge, _: &ClickEvent, _, cx| {
            if let Some(form) = forge.change_form_mut() {
                form.reviewers.retain(|kept| *kept != gone);
            }
            cx.notify();
        });
        removable_chip(&name, ladder, theme, remove)
    });
    let add = cx.listener(|forge, _: &ClickEvent, _, cx| forge.open_sheet(Sheet::Reviewers, cx));
    let row = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .children(chips)
        .child(
            parts::small_button(
                id("forge-change-add-reviewer"),
                say!(add),
                "plus",
                ladder,
                theme,
                add,
            )
            .named(say!(add_reviewer)),
        );
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .child(parts::caption(say!(reviewers), ladder, theme))
        .child(row)
}

fn removable_chip(
    name: &str,
    ladder: &Ladder,
    theme: &Theme,
    remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let label = say!(remove_name, name);
    design::tall(div(), parts::SMALL, ladder)
        .relative()
        .flex()
        .when(!ladder.narrow, Styled::flex_none)
        .items_center()
        .gap(design::space::XS)
        .px(design::space::MD)
        .border_1()
        .border_color(theme.border_strong)
        .text_type(ladder.secondary)
        .when(!ladder.narrow, Styled::whitespace_nowrap)
        .child(div().min_w_0().child(name.to_owned()))
        .child(design::icon("x", CHIP_CROSS).text_color(theme.foreground))
        .child(
            design::hit(
                id(format!("forge-reviewer-{name}")),
                parts::SMALL,
                parts::SMALL,
                px(1.),
                ladder,
            )
            .left_0()
            .right_0()
            .role(Role::Button)
            .aria_label(label)
            .focusable()
            .on_click(remove),
        )
}

pub(super) fn reviewers_sheet(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let skip = forge
        .change_form()
        .map(|form| form.reviewers.clone())
        .unwrap_or_default();
    let ask = parts::PeopleAsk {
        key: "forge-reviewers-sheet",
        title: say!(reviewers),
        caption: None,
        skip: &skip,
    };
    let add = |forge: &mut Forge, person: forge_contract::Principal, cx: &mut Context<Forge>| {
        if let Some(form) = forge.change_form_mut() {
            form.reviewers.push(person);
        }
        cx.notify();
    };
    parts::people_sheet(ask, add, forge, cx, ladder, theme)
}
