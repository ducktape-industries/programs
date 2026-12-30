//! Change name beside the reader's own picture, and the sheet it opens: the name they go by, Cancel and
//! Save. Both designs draw these, each at its own ladder.
use view::design::{Kind, Ladder};
use view::prelude::*;

use crate::Settings;
use crate::words;

const SHEET: &str = "settings/name";
const FIELD: &str = "settings/name/field";
const CHANGE: &str = "settings/name/change";

pub(crate) fn change(
    number: u64,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let pressed = cx.listener(move |v: &mut Settings, _: &ClickEvent, window, cx| {
        v.begin_rename(number, cx);
        window.focus(FIELD);
    });
    design::button(CHANGE, say!(change_name_ellipsis), ladder, theme, pressed)
        .kind(Kind::Outline)
        .small()
        .into_any_element()
}

pub(crate) fn sheet(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let (number, form) = view.name_shown()?;
    let busy = form.busy();
    let empty = words::RENAME_ACCOUNT.empty.said();
    let problem = form
        .problem()
        .map(|problem| words::problem_text(problem, empty));
    let name = Input::new(FIELD, &form.text, say!(account_name))
        .placeholder(words::RENAME_ACCOUNT.prompt.said())
        .required(true)
        .disabled(busy)
        .on_submit(cx.listener(move |v: &mut Settings, _: &(), _, cx| v.submit_rename(number, cx)));
    let cancel = cx.listener(move |v: &mut Settings, _: &ClickEvent, window, cx| {
        v.cancel_rename(number, cx);
        window.focus(CHANGE);
    });
    let save =
        cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.submit_rename(number, cx));
    let says = [
        words::RENAME_ACCOUNT.verb.said(),
        words::RENAME_ACCOUNT.busy.said(),
    ];
    let verbs = design::form_verbs(
        design::button("settings/name/cancel", say!(cancel), ladder, theme, cancel)
            .kind(Kind::Quiet),
        design::button(
            "settings/name/save",
            says[usize::from(busy)],
            ladder,
            theme,
            save,
        )
        .kind(Kind::Primary)
        .turns(says)
        .busy(busy),
    );
    let body = div()
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .p(design::space::BLOCK)
        .child(
            design::field(name, ladder, theme)
                .label(say!(account_name))
                .when_some(problem, design::Field::problem),
        )
        .child(verbs);
    let dismissed = cx.listener(move |v: &mut Settings, _: &(), _, cx| v.cancel_rename(number, cx));
    let sheet = design::changing_sheet(SHEET, say!(change_name), ladder, theme)
        .on_dismiss(dismissed)
        .child(design::sheet_title(
            "settings/name/head",
            say!(change_name),
            ladder,
            theme,
        ))
        .child(body);
    Some(sheet.into_any_element())
}
