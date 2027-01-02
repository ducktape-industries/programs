//! The sheet that adds a calendar by its address: the box for it, what the apps here make of it, and what
//! is in it before it stands on the days.
use calendar_contract::{Brought, Listed, Takes};
use view::design::{self, Kind, space};
use view::prelude::*;
use view::wire::TextChange;

use super::Look;
use super::over::{Asks, problem};
use crate::days::At;
use crate::{Calendar, words};

pub(super) fn sheet(view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let pasting = &view.pasting;
    let mut body = vec![
        design::quiet(say!(which_addresses_there_are), theme).into_any_element(),
        address(view, look, cx),
    ];
    if pasting.is_looking() {
        body.push(design::quiet(say!(looking_at_it), theme).into_any_element());
    }
    body.extend(pasting.why_not().map(|why| problem(why, look)));
    if let Some(takes) = pasting.takes() {
        if takes.is_empty() {
            body.push(design::quiet(say!(nobody_reads_that_address), theme).into_any_element());
        }
        let made = takes.iter().map(|takes| made(view, takes, look, cx));
        body.extend(made);
    }
    let turns_back = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
        view.leaves_the_address(cx);
    });
    let cancel = design::button(
        "calendar-address-cancel",
        say!(cancel),
        ladder,
        theme,
        turns_back,
    );
    let asks = Asks {
        id: "calendar-address-sheet",
        title: say!(add_by_its_address).to_owned(),
        stays: None,
        body,
        foot: Some(cancel.into_any_element()),
    };
    asks.drawn(look, cx)
}

/// The box, and the press that looks at what is in it.
fn address(view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let typed = &view.pasting.typed;
    let changed = cx.listener(|_: &mut Calendar, _: &TextChange, _, cx| cx.notify());
    let entered = cx.listener(|view: &mut Calendar, _: &(), _, cx| view.looks_at_the_address(cx));
    let input = Input::new("calendar-address", typed, say!(its_address))
        .placeholder(say!(its_address))
        .autocorrect(false)
        .on_change(changed)
        .on_submit(entered);
    let looks = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
        view.looks_at_the_address(cx);
    });
    let button = design::button(
        "calendar-address-look",
        say!(look_at_it),
        ladder,
        theme,
        looks,
    )
    .enabled(!typed.is_blank());
    let field = design::field_box(input, ladder, theme);
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(design::beside(div().child(field)))
        .child(button)
        .into_any_element()
}

/// An app by its icon and name, with what it makes of the address.
fn line(
    view: &Calendar,
    program: &str,
    says: String,
    does: Option<AnyElement>,
    look: Look,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let link = view.link_of(&format!("@{program}"));
    let (icon, name) = match link {
        Some(link) => view.shows_link(&link),
        None => ("link".to_owned(), program.to_owned()),
    };
    let said = design::beside(div())
        .flex()
        .flex_col()
        .child(div().font_weight(theme.strong).child(name))
        .child(div().text_color(theme.muted).child(says));
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(design::icon(&icon, ladder.icon).text_color(theme.muted))
        .child(said)
        .children(does)
        .into_any_element()
}

fn made(view: &Calendar, takes: &Takes, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    match takes {
        Takes::Not { program, why } => line(
            view,
            program,
            say!(doesnt_take_it, why = why.clone()),
            None,
            look,
        ),
        Takes::ByOp { program, op } => {
            let (to, op) = (program.clone(), op.clone());
            let brings = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
                view.has_it_brought(to.clone(), op.clone(), cx);
            });
            let button = design::button(
                "calendar-address-bring",
                say!(bring_it),
                ladder,
                theme,
                brings,
            );
            let is_out = view.sends.is_out();
            let button = button.kind(Kind::Primary).busy(is_out).into_any_element();
            let says = say!(can_bring_it).to_owned();
            line(view, program, says, Some(button), look)
        }
        Takes::Here(brought) => here(view, brought, look, cx),
    }
}

/// What came: the first things in it, and the press that has them stand on everybody's days.
fn here(view: &Calendar, brought: &Brought, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let list = brought.list.as_ref().and_then(|list| list.read());
    let Some(list) = list else {
        let says = match &brought.silent {
            Some(why) => say!(nothing_came_yet, why = why.clone()),
            None => say!(nothing_in_it_has_a_date).to_owned(),
        };
        return line(view, &brought.program, says, None, look);
    };
    let first = view.pasting.first();
    let nothing = first.is_some_and(<[Listed]>::is_empty);
    let nothing = nothing.then(|| design::quiet(say!(nothing_in_two_months), theme));
    let things = first.unwrap_or_default().iter().enumerate();
    let things = things.map(|(at, one)| thing(view, at, one, look));
    let things: Vec<_> = things.collect();
    let does = match list.shown.is_some() {
        true => design::quiet(say!(it_stands_here_already), theme).into_any_element(),
        false => {
            let address = list.address.clone();
            let shows = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
                view.shows_what_came(address.clone(), cx);
            });
            let words = say!(show_it_to_all);
            design::button("calendar-address-show", words, ladder, theme, shows)
                .kind(Kind::Primary)
                .into_any_element()
        }
    };
    div()
        .id("calendar-address-has")
        .role(Role::Group)
        .aria_label(list.name.clone())
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(div().font_weight(theme.strong).child(list.name))
        .children(things)
        .children(nothing)
        .child(div().flex().child(does))
        .into_any_element()
}

fn thing(view: &Calendar, at: usize, one: &Listed, look: Look) -> AnyElement {
    let theme = look.theme;
    let starts = At::read(&one.starts);
    let when = starts.map(|starts| words::at(starts, view.today));
    div()
        .id(("calendar-address-first", at))
        .flex()
        .flex_col()
        .child(div().child(one.title.clone()))
        .child(
            div()
                .text_type(look.ladder.secondary)
                .text_color(theme.muted)
                .child(when.unwrap_or_else(|| one.starts.clone())),
        )
        .into_any_element()
}
