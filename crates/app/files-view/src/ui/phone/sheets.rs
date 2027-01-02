//! The sheets over a phone's screen: the page's writes as a list, what a held row offers, and one
//! write's form with its fields, Cancel and a button that says what the write does.
use view::Div;
use view::design::space;

use super::*;
use crate::menu::{Item, Menu};
use crate::state::{file_glyph, name_of};
use crate::upload;
use crate::write::{Form, ListChoice, NAME_FIELD, Write};

const DETENTS: [f32; 2] = [0.5, 1.0];

const FORM_DETENTS: [f32; 1] = [1.0];

const TEXT_H: Pixels = px(200.);

pub(super) fn actions(view: &Files, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let path = view.page().path();
    if view.offers_nothing(&path) {
        return None;
    }
    let dismiss = cx.listener(|view: &mut Files, _: &(), _, cx| view.close_sheet(cx));
    let save = view.file_to_save(&path).map(|_| {
        let saved = path.clone();
        let save = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
            view.close_sheet(cx);
            view.save(&saved, cx);
        });
        design::sheet_row("files/save", say!(download), &k.ladder, &k.theme, save).icon("download")
    });
    let outside = crate::outside::row(view, &path, cx, k);
    let rows = view.offered(&path).into_iter().map(|write| {
        let id = format!("files/begin/{}", write.slug());
        let danger = matches!(write, Write::Remove { .. });
        let glyph = write.glyph();
        let label = words::verb(&write);
        let begin = cx
            .listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.begin(write.clone(), cx));
        design::sheet_row(id, label, &k.ladder, &k.theme, begin)
            .icon(glyph)
            .when(danger, design::SheetRow::danger)
    });
    let listed = listed().children(save).children(outside).children(rows);
    Some(
        design::sheet("files/actions-sheet", say!(actions), &k.ladder, &k.theme)
            .detents(DETENTS)
            .on_dismiss(dismiss)
            .child(listed)
            .into_any_element(),
    )
}

pub(super) fn menu(view: &Files, menu: &Menu, cx: Cx, k: &Kit) -> AnyElement {
    let dismiss = cx.listener(|view: &mut Files, _: &(), _, cx| view.close_sheet(cx));
    let rows = view.items(&menu.on).into_iter().map(|item| {
        let id = format!("files/menu/{}", item.slug());
        let (label, glyph) = (item.label(), item.glyph());
        let danger = matches!(item, Item::Write(Write::Remove { .. }));
        let run = cx.listener(move |view: &mut Files, _: &ClickEvent, window, cx| {
            view.run(item.clone(), window, cx)
        });
        design::sheet_row(id, label, &k.ladder, &k.theme, run)
            .icon(glyph)
            .when(danger, design::SheetRow::danger)
    });
    let on = name_of(menu.on.path()).to_owned();
    let title = design::sheet_title("files/menu/head", on.clone(), &k.ladder, &k.theme);
    design::sheet("files/menu-sheet", on, &k.ladder, &k.theme)
        .detents(DETENTS)
        .on_dismiss(dismiss)
        .child(title)
        .child(listed().children(rows))
        .into_any_element()
}

fn listed() -> Div {
    div().flex().flex_col().pb(space::BLOCK)
}

pub(super) fn form(form: &Form, cx: Cx, k: &Kit) -> AnyElement {
    let title = words::form_title(&form.write);
    let dismiss = cx.listener(|view: &mut Files, _: &(), _, cx| view.close_sheet(cx));
    let removes = match &form.write {
        Write::Remove { path, thing } => Some(
            div()
                .text_type(k.ladder.secondary)
                .text_color(k.theme.muted)
                .child(words::removes(path, *thing)),
        ),
        _ => None,
    };
    let refused = form.refused.as_ref().map(|why| {
        div()
            .id("files/write/refused")
            .text_type(k.ladder.secondary)
            .text_color(k.theme.danger)
            .child(why.clone())
    });
    let refusal = form.refused.clone().map(design::Said::alert);
    let told = (form.refusal_told).tells("files/write/refused-told", refusal, cx);
    let body = div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .p(space::BLOCK)
        .children(removes)
        .children(naming(form, cx, k))
        .children(text(form, k))
        .children(list(form, cx, k))
        .children(picked(form, k))
        .child(message(form, cx, k))
        .children(refused)
        .child(told)
        .child(verbs(form, cx, k));
    design::sheet("files/write", title.clone(), &k.ladder, &k.theme)
        .detents(FORM_DETENTS)
        .on_dismiss(dismiss)
        .child(design::sheet_title(
            "files/write/head",
            title,
            &k.ladder,
            &k.theme,
        ))
        .child(body)
        .into_any_element()
}

fn naming(form: &Form, cx: Cx, k: &Kit) -> Option<impl IntoElement> {
    let naming = form.write.naming()?;
    let label = words::naming(naming);
    let input = Input::new(NAME_FIELD, &form.name, label).w_full();
    let input = match form.write.takes_text() {
        true => input,
        false => input.on_submit(
            cx.listener(|view: &mut Files, _: &(), window, cx| view.send_form(window, cx)),
        ),
    };
    Some(
        design::field(input, &k.ladder, &k.theme)
            .label(label)
            .when_some(form.problem.clone(), design::Field::problem),
    )
}

fn text(form: &Form, k: &Kit) -> Option<impl IntoElement> {
    if !form.write.takes_text() {
        return None;
    }
    let area = Textarea::new("files/write/text", &form.text, say!(text))
        .disabled(form.sending)
        .w_full()
        .h(TEXT_H);
    Some(
        design::field(area, &k.ladder, &k.theme)
            .label(say!(text))
            .mono(),
    )
}

fn list(form: &Form, cx: Cx, k: &Kit) -> Option<Div> {
    if !form.takes_list() {
        return None;
    }
    let choices = crate::ui::list_choices(form, cx, k);
    let below = match form.list {
        ListChoice::Listed => Some(
            design::field(crate::ui::listed_input(form), &k.ladder, &k.theme)
                .label(say!(names_or_account_numbers_with))
                .into_any_element(),
        ),
        ListChoice::AsItsFolder => Some(
            div()
                .text_type(k.ladder.secondary)
                .text_color(k.theme.muted)
                .child(say!(whoever_can_edit_its_folder))
                .into_any_element(),
        ),
        ListChoice::OnlyMe | ListChoice::Anyone => None,
    };
    Some(
        div()
            .flex()
            .flex_col()
            .gap(space::SM)
            .child(
                div()
                    .text_type(k.ladder.secondary)
                    .text_color(k.theme.muted)
                    .child(say!(who_can_edit_it)),
            )
            .child(choices)
            .children(below),
    )
}

fn picked(form: &Form, k: &Kit) -> Option<Div> {
    if form.upload.is_empty() {
        return None;
    }
    let rows = form.upload.iter().enumerate().map(|(index, file)| {
        let size = view::design::byte_size(file.size);
        let caption = match (&file.path, &file.refused) {
            (Err(why), _) | (Ok(_), Some(why)) => why.clone(),
            (Ok(_), None) if file.replaces => format!("{size} · {}", say!(replaces_file_there)),
            (Ok(_), None) => size,
        };
        still_row(
            ElementId::Name(format!("files/upload/{index}").into()),
            file_glyph(&file.name),
            file.name.clone(),
            parts::caption(caption, k),
            k,
        )
    });
    let none = upload::sent(&form.upload)
        .is_empty()
        .then(|| quiet("files/upload/none", say!(none_of_these_files_can), k));
    Some(div().flex().flex_col().children(rows).children(none))
}

fn message(form: &Form, cx: Cx, k: &Kit) -> impl IntoElement {
    let submit = cx.listener(|view: &mut Files, _: &(), window, cx| view.send_form(window, cx));
    let input = Input::new(
        "files/write/message",
        &form.message,
        say!(message_in_history),
    )
    .w_full()
    .placeholder(form.placeholder())
    .on_submit(submit);
    design::field(input, &k.ladder, &k.theme).label(say!(message_in_history))
}

fn verbs(form: &Form, cx: Cx, k: &Kit) -> Div {
    let cancel = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.close_sheet(cx));
    let commit =
        cx.listener(|view: &mut Files, _: &ClickEvent, window, cx| view.send_form(window, cx));
    let verb = words::commit(&form.write, form.sending, form.progress());
    design::form_verbs(
        design::button(
            "files/write/cancel",
            say!(cancel),
            &k.ladder,
            &k.theme,
            cancel,
        )
        .kind(design::Kind::Quiet),
        design::button("files/write/submit", verb, &k.ladder, &k.theme, commit)
            .kind(design::Kind::Primary)
            .turns(words::turns(&form.write))
            .enabled(form.committable())
            .busy(form.sending),
    )
}
