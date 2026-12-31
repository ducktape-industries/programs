//! The calls at a thing as people meet them: what starts one or leads into the one on there, and the line
//! over the thing that says who talks (README).
use abi::AccountNumber;
use view::Div;
use view::accounts::{Accounts, Principal};
use view::design::{self, Kind, Ladder, space};
use view::prelude::*;

use crate::{Address, Calls, On, Shows, open};

pub const GLYPH: &str = "headphones";

const FACES: usize = 3;

/// What the line is drawn with: the view's own faces among it.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    pub accounts: &'a Accounts,
    pub ladder: &'a Ladder,
    pub theme: &'a Theme,
}

/// What a press at `at` does: starts a call there, joins the one on, or goes back into it. None where the
/// reader can come into none.
pub fn called(calls: &Calls, at: &Address) -> Option<Words> {
    calls.is_offered(at).then(|| match calls.on(at) {
        None => crate::sentences::start_a_huddle,
        Some(On {
            has_reader: true, ..
        }) => crate::sentences::return_to_the_huddle,
        Some(_) => crate::sentences::join_the_huddle,
    })
}

/// The button for the head of a thing.
pub fn button<V: Shows>(
    calls: &Calls,
    at: &Address,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<V>,
) -> Option<AnyElement> {
    let called = called(calls, at)?;
    let glyph = design::icon(GLYPH, ladder.icon).when(calls.on(at).is_some(), |glyph| {
        glyph.text_color(theme.success)
    });
    let button = design::icon_button("call-here", glyph, called, ladder, theme, opens(at, cx));
    Some(button.busy(calls.is_opening()).into_any_element())
}

/// Over the thing while a call is on there.
pub fn line<V: Shows>(
    calls: &Calls,
    at: &Address,
    shown: Shown,
    cx: &Context<V>,
) -> Option<AnyElement> {
    if !calls.is_offered(at) {
        return None;
    }
    let on = calls.on(at)?;
    let Shown {
        accounts,
        ladder,
        theme,
    } = shown;
    let names = names(on, calls.reader(), accounts);
    let whole = says(on, &names);
    let words = match ladder.touch {
        true => design::listed(&names),
        false => whole.clone(),
    };
    let are_named = !names.iter().any(String::is_empty);
    let words = div()
        .id("call-people")
        .flex_1()
        .min_w_0()
        .truncate()
        .child(words)
        .when(are_named, |words| {
            words
                .role(Role::Status)
                .aria_live(view::accesskit::Live::Polite)
                .aria_label(whole)
        });
    let does = match on.has_reader {
        true => say!(go_back),
        false => say!(join),
    };
    let enters = design::button("call-enter", does, ladder, theme, opens(at, cx))
        .kind(Kind::Outline)
        .small()
        .busy(calls.is_opening());
    let line = div()
        .id("call-line")
        .px(space::BLOCK)
        .py(space::SM)
        .flex()
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(
            design::icon(GLYPH, ladder.icon_row)
                .flex_none()
                .text_color(theme.success),
        )
        .child(faces(on.joined, shown))
        .child(accounts.once_named(words, names.iter().map(String::as_str)))
        .child(div().flex_none().child(enters));
    Some(line.into_any_element())
}

fn opens<V: Shows>(
    at: &Address,
    cx: &Context<V>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<V> {
    let at = at.clone();
    cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| open(view, at.clone(), cx))
}

/// Who is in the call, the reader first and as herself.
fn names(on: On, reader: Option<AccountNumber>, accounts: &Accounts) -> Vec<String> {
    let me = on.has_reader.then(|| say!(you).to_owned());
    let others = on.joined.iter().filter(|joined| Some(**joined) != reader);
    let others = others.map(|joined| accounts.names().member(&Principal::Account(*joined)));
    me.into_iter().chain(others).collect()
}

fn says(on: On, names: &[String]) -> String {
    match names {
        [_] if on.has_reader => say!(you_are_in_a_huddle_here).to_owned(),
        [name] => say!(name_is_in_a_huddle_here, name),
        names => {
            let names = design::listed(names);
            say!(names_are_in_a_huddle_here, names)
        }
    }
}

fn faces(joined: &[AccountNumber], shown: Shown) -> Div {
    let Shown {
        accounts,
        ladder,
        theme,
    } = shown;
    let side = match ladder.touch {
        true => ladder.avatar_inline,
        false => ladder.avatar,
    };
    let each = joined.iter().take(FACES).map(|joined| {
        let face = design::face(accounts.faces().of(*joined), side, theme);
        div().flex_none().ml(-space::SM).child(face)
    });
    let group = div().flex_none().flex().items_center().pl(space::SM);
    group.children(each)
}
