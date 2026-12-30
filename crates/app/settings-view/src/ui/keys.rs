//! A reader's keys, as both designs draw them: this device first, each key's name and what needs
//! the reader on its line, when it was added, how it signs and its short value small under it,
//! and ⋯ opening the key's sheet, which holds its details and its removal.
use view::design::Ladder;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::Settings;
use crate::queries::{Key, Seat};
use crate::state::Form;
use crate::words;

const SHEET: &str = "settings/key-sheet";
const COPY: &str = "settings/key-sheet/copy";

pub(crate) fn rows(
    view: &Settings,
    keys: &[Key],
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<Stateful<Div>> {
    let mine = design::unhex(&view.session.signer).unwrap_or_default();
    let numbered = keys.iter().enumerate();
    let this_device = numbered.clone().filter(|(_, key)| key.key == mine);
    let others = numbered.filter(|(_, key)| key.key != mine);
    this_device
        .chain(others)
        .map(|(index, key)| {
            let label = words::key_label(key.label.as_deref(), index);
            let is_this = key.key == mine;
            let listed = Stands::Listed { is_this };
            row(view, label, key, listed, cx, ladder, theme)
        })
        .collect()
}

#[derive(Clone, Copy)]
pub(crate) enum Stands {
    Alone,
    Listed { is_this: bool },
}

pub(crate) fn row(
    view: &Settings,
    label: String,
    key: &Key,
    stands: Stands,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let hex = abi::hex(&key.key);
    let (this, opens) = match stands {
        Stands::Alone => (true, false),
        Stands::Listed { is_this } => (is_this, true),
    };
    let this_device = this.then(|| {
        design::badge(
            format!("settings/key/{hex}/this"),
            words::THIS_DEVICE,
            ladder,
            theme.accent,
            theme.accent_soft,
        )
    });
    let pending = words::removal_pending(view.removal_of(key)).map(|pending| {
        design::badge(
            format!("settings/key/{hex}/pending"),
            pending,
            ladder,
            theme.danger,
            theme.danger_soft,
        )
    });
    let validator = key.validator.then(|| {
        design::badge(
            format!("settings/key/{hex}/validator"),
            say!(validator),
            ladder,
            theme.success,
            theme.success_soft,
        )
    });
    let title = design::wraps(div(), ladder)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_w_0()
        .child(design::row_title(label.clone(), ladder, theme).font_weight(FontWeight::MEDIUM))
        .children(this_device)
        .children(pending)
        .children(validator);
    let id = format!("settings/key/{hex}/details");
    let details = match opens {
        true => design::row_caption(words::key_details(key), ladder, theme).id(id),
        false => {
            let details = words::lone_key_details(key);
            let whole = format!("settings/key/{hex}/copy");
            let whole = design::value_to_copy(whole, say!(this_key), hex.clone(), ladder, theme)
                .shown(details.drawn)
                .heard(details.read);
            div()
                .id(id)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(whole.copies(&view.answers, |view| &mut view.answers, cx))
        }
    };
    let lines = design::row_words(title).child(details);
    let more = opens.then(|| {
        let opened = key.key.clone();
        let open = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
            v.open_key_sheet(opened.clone(), cx)
        });
        design::icon_button(
            format!("settings/key/{hex}/more"),
            design::icon("ellipsis", ladder.icon),
            words::key_actions(&label),
            ladder,
            theme,
            open,
        )
    });
    let row = match ladder.touch {
        true => design::row(format!("settings/key/{hex}"), ladder, theme).min_h(ladder.row_tall),
        false => design::table_row(format!("settings/key/{hex}"), ladder, theme)
            .gap(design::space::LG)
            .py(design::space::SM),
    };
    design::wraps(row, ladder).child(lines).children(more)
}

pub(crate) fn sheet(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let open = view.key_sheet.as_ref()?;
    let Some(Some(Seat::Account(account))) = view.account.ready() else {
        return None;
    };
    let (index, key) = account
        .keys
        .iter()
        .enumerate()
        .find(|(_, key)| key.key == *open)?;
    let mine = design::unhex(&view.session.signer).unwrap_or_default();
    let this = key.key == mine;
    let hex = abi::hex(&key.key);
    let label = words::key_label(key.label.as_deref(), index);
    let (verb, said) = words::removal(view.removal_of(key), this);
    let form = view.remove_key.get(&key.key);
    let busy = form.is_some_and(|form| form.busy());
    let line = |id: &str, text: String, color: Hsla| {
        div()
            .id(format!("{SHEET}/{id}"))
            .text_type(ladder.caption)
            .text_color(color)
            .child(text)
    };
    let lettered =
        |id: &str, key: words::KeyLine| design::read_as(line(id, key.drawn, theme.muted), key.read);
    let head = design::sheet_title(format!("{SHEET}/head"), label.clone(), ladder, theme)
        .children(
            key.added_at
                .map(|at| line("added", words::added(at), theme.muted)),
        )
        .child(lettered("key", words::signs_with(key)))
        .child(lettered("fingerprint", words::fingerprint(&key.key)))
        .children(said.map(|said| line("said", said, theme.danger)));
    let whole = hex.clone();
    let copy = cx.listener(move |_: &mut Settings, _: &ClickEvent, _, cx| {
        design::copies(
            whole.clone(),
            COPY,
            |view: &mut Settings| &mut view.answers,
            cx,
        )
    });
    let copy = design::sheet_row(COPY, say!(copy_key), ladder, theme, copy)
        .icon("copy")
        .done(say!(copied), view.answers.of(COPY, cx));
    let removed = key.key.clone();
    let pressed = cx
        .listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.remove_key(removed.clone(), cx));
    let remove = verb.map(|verb| {
        let label = if busy { say!(working) } else { verb };
        design::sheet_row(
            format!("settings/key/{hex}/remove"),
            label,
            ladder,
            theme,
            pressed,
        )
        .danger()
        .busy(busy)
    });
    let refused = form.and_then(Form::problem).map(|problem| {
        let refused = line("refused", words::problem_text(problem, ""), theme.danger);
        design::alerted(refused)
            .px(design::space::BLOCK)
            .py(design::space::SM)
    });
    let cancel = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.close_key_sheet(cx));
    let dismissed = cx.listener(|v: &mut Settings, _: &(), _, cx| v.close_key_sheet(cx));
    let body = div()
        .flex()
        .flex_col()
        .child(head)
        .child(copy)
        .children(remove)
        .children(refused)
        .child(design::sheet_row(
            format!("{SHEET}/cancel"),
            say!(cancel),
            ladder,
            theme,
            cancel,
        ));
    let sheet = design::changing_sheet(SHEET, label, ladder, theme)
        .on_dismiss(dismissed)
        .child(body);
    Some(sheet.into_any_element())
}
