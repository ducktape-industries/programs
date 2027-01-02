//! The desktop's pages, under a pointer: the tabs over the page, and in a pane wide enough for two columns
//! ([`Layout`]) a snapshot beside the history and a file beside the list it was opened from. One a link opened
//! stands alone. A write's form is a sheet over it all; the phone's screens are `phone/`, which reads none of this.
use view::design::space;
use view::prelude::*;
use view::{Div, Stateful};

use crate::actions::DONE;
use crate::finding::asked_in;
use crate::state::{Note, ROOT, Route, parent_of};
use crate::words;
use crate::write::{Form, ListChoice};
use crate::{Cx, Files, Kit};

pub(crate) mod file;
pub(crate) mod folder;
mod form;
mod history;
mod menu;
pub(crate) mod phone;
mod picture;
mod places;
pub(crate) mod to_come;

pub(crate) use menu::{carries, menued};

const BAR_H: Pixels = px(44.);
const ROW_H: Pixels = px(40.);
const FIND_W: view::Rems = design::rem(280.);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Narrow,
    Split,
}

const LIST_KEEPS: f32 = 460.;
const DETAIL_KEEPS: f32 = 520.;
const DIVIDER_W: f32 = 1.;

fn list_pane(view: &Files) -> design::SidePane {
    let pane = design::SidePane::before(LIST_KEEPS, DETAIL_KEEPS + DIVIDER_W);
    match view.list_width {
        Some(width) => pane.wants(width),
        None => pane.wants_share(0.5),
    }
}

pub(crate) fn render(view: &Files, cx: Cx, k: &Kit) -> AnyElement {
    let list = list_pane(view);
    let layout = match cx.measure(move |size| list.docks(size.width)) {
        true => Layout::Split,
        false => Layout::Narrow,
    };
    let files = div()
        .id("files")
        .size_full()
        .flex()
        .bg(k.theme.background)
        .text_color(k.theme.foreground)
        .text_type(design::text::BODY);
    let files = files
        .flex_col()
        .child(bar(view, cx, k))
        .children(note(view, cx, k))
        .child(
            div()
                .id("files-main")
                .relative()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(body(view, layout, cx, k))
                .children(coming(view, k)),
        );
    let form = form::sheet(view, cx, k);
    let policy = crate::policies::sheet(view, &k.ladder, &k.theme);
    let seal = crate::sealing::sheet(view, cx, &k.ladder, &k.theme);
    let links = crate::outside::sheet(view, cx, k);
    let files = files.children(form).children(policy).children(seal);
    let files = files.children(links);
    let files = files.children(view.aloud(cx));
    menu::over(view, files, cx, k)
}

const READ_UNSEEN_MS: u32 = 200;

fn coming(view: &Files, k: &Kit) -> Option<Stateful<Div>> {
    let is_finding = (view.finding.hits()).is_some_and(view::Paged::stands_in);
    let is_coming = view.left.is_some() | is_finding;
    let says_so_itself = matches!(view.page(), Route::Linked(_));
    if !is_coming | says_so_itself {
        return None;
    }
    let reads = match view.pages.top() {
        Route::Found(_) => say!(looking_for_it),
        Route::History => say!(reading_history),
        _ => say!(reading_folder),
    };
    let once_it_lasts = design::along(0, READ_UNSEEN_MS, [0., 0., 1., 1.]);
    let shown = div()
        .id("files-coming")
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .motion(design::fades_from(0., once_it_lasts));
    Some(shown.child(design::top_bar("bar", reads, &k.theme)))
}

fn page(view: &Files, cx: Cx, k: &Kit) -> Stateful<Div> {
    let drawn = match view.page().clone() {
        Route::File(path) => {
            let scroll = Some(&view.page_scroll);
            return file::room("files-page", (view, &path), scroll, cx, k);
        }
        Route::Places => places::places(view, cx, k),
        Route::Folder(path) => folder::folder(view, &path, None, false, cx, k),
        Route::Linked(_) => linked(view, cx, k),
        Route::History => history::history(view, None, cx, k),
        Route::Snapshot(id) => history::snapshot(view, id, cx, k),
        Route::Found(_) => crate::found::found(view, cx, k),
    };
    scrolled("files-page", drawn).track_scroll(&view.page_scroll)
}

fn body(view: &Files, layout: Layout, cx: Cx, k: &Kit) -> AnyElement {
    if layout != Layout::Split {
        return page(view, cx, k).into_any_element();
    }
    let detail = |drawn| scrolled("files-detail", drawn);
    let (list, detail) = match view.page().clone() {
        Route::Places => {
            return scrolled("files-page", places::places(view, cx, k)).into_any_element();
        }
        Route::Linked(_) => {
            return scrolled("files-page", linked(view, cx, k)).into_any_element();
        }
        Route::File(_) if !view.is_from_a_list() => return page(view, cx, k).into_any_element(),
        Route::Folder(path) => {
            let folder = view.folder_at(&path);
            let has_rows = folder.is_some_and(|folder| !folder.shown().is_empty());
            (
                folder::folder(view, &path, None, true, cx, k),
                detail(hint(say!(open_file_to_see_it), has_rows, k)),
            )
        }
        Route::Found(_) => (
            crate::found::found(view, cx, k),
            detail(hint(say!(open_file_to_see_it), view.draws_hits(), k)),
        ),
        Route::File(path) => {
            let is_a_hit = asked_in(view.on_screen()).is_some();
            let list = match is_a_hit {
                true => crate::found::found(view, cx, k),
                false => folder::folder(view, parent_of(&path), Some(&path), true, cx, k),
            };
            (list, file::room("files-detail", (view, &path), None, cx, k))
        }
        Route::History => {
            let history = view.history.as_ref();
            let has_rows = history.is_some_and(|history| !history.rows().is_empty());
            (
                history::history(view, None, cx, k),
                detail(hint(say!(open_snapshot_to_see_what), has_rows, k)),
            )
        }
        Route::Snapshot(id) => (
            history::history(view, Some(id), cx, k),
            detail(history::snapshot(view, id, cx, k)),
        ),
    };
    div()
        .id("files-split")
        .flex_1()
        .min_h(px(0.))
        .flex()
        .child(list_pane(view).pane(scrolled("files-list", list).track_scroll(&view.list_scroll)))
        .child(design::divider(
            "files-list-resize",
            say!(resize_file_list),
            |view, size| list_pane(view).held(size),
            &k.theme,
            cx,
            |view, width| view.list_width = Some(width),
        ))
        .child(list_pane(view).rest(detail))
        .into_any_element()
}

fn linked(view: &Files, cx: Cx, k: &Kit) -> AnyElement {
    match view.unopened() {
        Some(refusal) => refused("files-linked", refusal, cx, k),
        None => to_come::linked(k),
    }
}

fn scrolled(id: &'static str, content: AnyElement) -> Stateful<Div> {
    filling(id).overflow_scroll().child(content)
}

fn filling(id: &'static str) -> Stateful<Div> {
    div().id(id).flex_1().min_w_0().min_h(px(0.))
}

fn hint(sentence: &'static str, has_rows: bool, k: &Kit) -> AnyElement {
    let said = has_rows.then(|| {
        design::quiet(sentence, &k.theme)
            .id("files-hint")
            .px(space::BLOCK)
            .py(space::LG)
    });
    div().children(said).into_any_element()
}

fn bar(view: &Files, cx: Cx, k: &Kit) -> impl IntoElement {
    let tabs = [
        ("places", say!(places), Route::Places),
        ("history", say!(history), Route::History),
    ];
    let shown = match view.page() {
        Route::History | Route::Snapshot(_) => 1,
        Route::Places | Route::Folder(_) | Route::File(_) | Route::Linked(_) | Route::Found(_) => 0,
    };
    let routes: Vec<Route> = tabs.iter().map(|(_, _, route)| route.clone()).collect();
    let count = routes.len();
    let moved = routes.clone();
    let tab_list = design::composite("files-tabs", Role::TabList, say!(pages))
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(shown, count)
        .on_move(cx.processor(move |view: &mut Files, index: usize, _, cx| {
            view.open_from_places(moved[index].clone(), cx)
        }))
        .on_press(
            cx.listener(move |view: &mut Files, press: &design::Press, _, cx| {
                view.open_from_places(routes[press.index].clone(), cx)
            }),
        );
    let made = tab_list.items();
    let items = tabs
        .into_iter()
        .enumerate()
        .map(|(index, (key, label, _))| {
            let active = index == shown;
            made.placed(
                index,
                design::tab(
                    format!("files/tab/{key}"),
                    label,
                    active,
                    &k.ladder,
                    &k.theme,
                    made.click(index),
                )
                .h_full()
                .mx(space::XXS),
                Role::Tab,
            )
        });
    let find = crate::found::field(view, cx, k);
    div()
        .id("files-bar")
        .w_full()
        .h(BAR_H)
        .flex()
        .items_center()
        .px(space::MD)
        .border_b_1()
        .border_color(k.theme.border)
        .child(
            tab_list
                .build()
                .h_full()
                .flex()
                .items_center()
                .children(items),
        )
        .child(div().flex_1())
        .children(find.map(|find| find.flex_shrink(1.).w(FIND_W).min_w_0()))
}

fn note(view: &Files, cx: Cx, k: &Kit) -> Option<Div> {
    let line = div()
        .px(space::BLOCK)
        .py(space::SM)
        .border_b_1()
        .border_color(k.theme.border)
        .bg(k.theme.surface)
        .text_type(design::text::SECONDARY)
        .text_color(k.theme.muted);
    noted(view, cx, k, line)
}

fn noted(view: &Files, cx: Cx, k: &Kit, line: Div) -> Option<Div> {
    let note = view.note.as_ref()?;
    let said = words::note(note);
    if let Note::Refused(_) = note {
        let dismiss = cx.listener(|view: &mut Files, _: &(), _, cx| view.dismiss_note(cx));
        let (ladder, theme) = (&k.ladder, &k.theme);
        let refused = design::goes_line(DONE, said.clone(), said, line, ladder, theme, dismiss);
        return Some(refused);
    }
    let answered = view.answers.of(DONE, cx)?;
    let line = line.child(said.clone());
    design::done_line(said, answered, line, &k.theme)
}

const CRUMB_REACHES: view::Rems = design::rem(3.);
const COPIED_PATH: &str = "files-path";

fn crumbs(view: &Files, path: &str, cx: Cx, k: &Kit) -> Stateful<Div> {
    let mut folders = vec![(ROOT.to_owned(), say!(everything).to_owned())];
    let mut at = String::new();
    for segment in path.split('/').filter(|segment| !segment.is_empty()) {
        at = format!("{at}/{segment}");
        folders.push((at.clone(), segment.to_owned()));
    }
    let last = folders.len() - 1;
    let zip = view.file_at(path).and_then(|file| file.zip.as_deref());
    let crumbs = folders
        .into_iter()
        .enumerate()
        .map(|(index, (folder, label))| {
            let here = index == last;
            let past_a_zip = zip.is_some_and(|zip| folder.len() > zip.len());
            let route = match zip == Some(folder.as_str()) {
                true => Route::File(folder.clone()),
                false => Route::Folder(folder.clone()),
            };
            let crumb = div()
                .id(ElementId::Name(format!("files/crumb:{folder}").into()))
                .min_h(k.ladder.hit)
                .flex()
                .items_center()
                .child(label);
            match (here, past_a_zip) {
                (true, _) => crumb.text_color(k.theme.foreground),
                (false, true) => crumb.text_color(k.theme.muted),
                (false, false) => menu::carries(crumb, &folder, view)
                    .px(CRUMB_REACHES)
                    .mx(-CRUMB_REACHES)
                    .text_color(k.theme.muted)
                    .hover(|style| style.text_decoration_1())
                    .role(Role::Link)
                    .focusable()
                    .on_click(
                        cx.listener(move |view: &mut Files, event: &ClickEvent, _, cx| {
                            view.open_from_places(route.clone(), cx);
                            view.keys_follow(event);
                        }),
                    ),
            }
        });
    div()
        .id("files-crumbs")
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::XS)
        .px(space::BLOCK)
        .pt(space::MD)
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(design::text::SECONDARY)
        .role(Role::Navigation)
        .aria_label(say!(path))
        .children(with_slashes(crumbs, k))
        .children((path != ROOT).then(|| copies_the_path(view, path, cx, k)))
}

fn copies_the_path(view: &Files, path: &str, cx: Cx, k: &Kit) -> AnyElement {
    let copied = format!("{COPIED_PATH}:{path}");
    let answer = view.answers.of(&copied, cx);
    let named = words::copy_aloud(path);
    let path = path.to_owned();
    let copy = cx.listener(move |_: &mut Files, _: &ClickEvent, _, cx| {
        design::copies(path.clone(), copied.clone(), |view| &mut view.answers, cx)
    });
    design::icon_button(
        COPIED_PATH,
        design::done_icon("copy", say!(copied), answer, k.ladder.icon_row, &k.theme),
        named,
        &k.ladder,
        &k.theme,
        copy,
    )
    .into_any_element()
}

fn with_slashes(crumbs: impl Iterator<Item = Stateful<Div>>, k: &Kit) -> Vec<AnyElement> {
    let mut out = Vec::new();
    for (index, crumb) in crumbs.enumerate() {
        if index > 0 {
            out.push(
                div()
                    .text_color(k.theme.faint)
                    .child("/")
                    .into_any_element(),
            );
        }
        out.push(crumb.into_any_element());
    }
    out
}

fn heading(id: &str, title: &str, right: Option<String>, k: &Kit) -> Stateful<Div> {
    design::section_head(
        ElementId::Name(id.to_owned().into()),
        title.to_owned(),
        &k.ladder,
        &k.theme,
    )
    .children(right)
}

fn title(id: &str, text: &str, under: Option<String>, k: &Kit) -> Div {
    design::section(&k.theme).child(named(id, text, under, k))
}

fn named(id: &str, text: &str, under: Option<String>, k: &Kit) -> Div {
    design::status_line(
        design::heading(
            ElementId::Name(id.to_owned().into()),
            text.to_owned(),
            1,
            &k.theme,
        ),
        None,
        under.map(SharedString::from),
        None,
        &k.ladder,
        &k.theme,
    )
}

fn row_look(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: impl IntoElement,
    aside: impl IntoElement,
    k: &Kit,
) -> Stateful<Div> {
    design::table_row(id, &k.ladder, &k.theme)
        .px(space::BLOCK)
        .child(design::icon(glyph, k.ladder.icon_row).text_color(k.theme.muted))
        .child(design::cell(design::Column::Share(1.), label))
        .child(div().flex_none().text_color(k.theme.muted).child(aside))
}

fn row(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: String,
    aside: impl IntoElement,
    k: &Kit,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    pointed_row(row_look(id, glyph, label, aside, k), k)
        .role(Role::Button)
        .focusable()
        .on_click(press)
}

fn pointed_row(row: Stateful<Div>, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    row.hover(move |style| style.bg(theme.surface))
}

pub(crate) fn mark(row: Stateful<Div>, marked: bool, k: &Kit) -> Stateful<Div> {
    row.when(marked, |row| {
        row.bg(k.theme.accent_soft)
            .aria_current(view::accesskit::AriaCurrent::Page)
    })
}

fn line(label: &'static str, value: impl IntoElement, k: &Kit) -> Div {
    design::fact(label, value, &k.ladder, &k.theme)
}

pub(crate) fn refused(name: &str, refusal: &Error, cx: Cx, k: &Kit) -> AnyElement {
    let retry = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.read_page(cx));
    design::refused(name, design::sentence(refusal), &k.ladder, &k.theme, retry)
        .m(space::BLOCK)
        .into_any_element()
}

fn actions(view: &Files, path: &str, cx: Cx, k: &Kit) -> Option<Div> {
    let buttons = action_buttons(view, path, cx, k);
    if buttons.is_empty() {
        return None;
    }
    Some(
        div()
            .flex()
            .flex_wrap()
            .gap(space::SM)
            .px(design::space::BLOCK)
            .py(space::SM)
            .children(buttons),
    )
}

fn action_buttons(view: &Files, path: &str, cx: Cx, k: &Kit) -> Vec<AnyElement> {
    let (ladder, theme) = (&k.ladder, &k.theme);
    let save = save_file(view, path, cx).map(|save| {
        design::header_action(
            "files/save",
            "download",
            say!(download),
            ladder,
            theme,
            save,
        )
        .busy(view.is_saving(path))
        .into_any_element()
    });
    let writes = view.offered(path).into_iter().map(|write| {
        let id = format!("files/begin/{}", write.slug());
        let (label, named) = (words::verb(&write), words::called_aloud(&write));
        let glyph = write.glyph();
        let begin = cx
            .listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.begin(write.clone(), cx));
        design::header_action(id, glyph, label, ladder, theme, begin)
            .named(named)
            .into_any_element()
    });
    let writes: Vec<AnyElement> = writes.collect();
    let outside = crate::outside::button(view, path, cx, k);
    let all = save.into_iter().chain(writes).chain(outside);
    all.collect()
}

pub(crate) fn download(
    id: &'static str,
    view: &Files,
    path: &str,
    cx: Cx,
    k: &Kit,
) -> Option<impl IntoElement + use<>> {
    let save = save_file(view, path, cx)?;
    Some(
        design::button(id, say!(download), &k.ladder, &k.theme, save)
            .kind(design::Kind::Outline)
            .busy(view.is_saving(path)),
    )
}

fn save_file(
    view: &Files,
    path: &str,
    cx: Cx,
) -> Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<>> {
    view.file_to_save(path)?;
    let saved = path.to_owned();
    Some(cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.save(&saved, cx)))
}

fn data(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(design::text::SECONDARY)
        .child(text.into())
}

pub(crate) fn list_choices(form: &Form, cx: Cx, k: &Kit) -> Stateful<Div> {
    let picked = ListChoice::ALL
        .iter()
        .position(|choice| *choice == form.list);
    let choices = ListChoice::ALL.map(|choice| {
        (
            ElementId::Name(format!("files/write/list/{}", choice.slug()).into()),
            SharedString::from(words::list_choice(choice)),
        )
    });
    design::segmented(
        "files/write/list",
        say!(who_can_edit_it),
        &k.ladder,
        &k.theme,
        picked,
        choices,
        cx.processor(|view: &mut Files, index: usize, _, cx| {
            if let Some(choice) = ListChoice::ALL.get(index) {
                view.with_form(|form, cx| form.pick_list(*choice, cx), cx);
            }
        }),
    )
}

pub(crate) fn listed_input(form: &Form) -> Input {
    Input::new(
        "files/write/listed",
        &form.listed,
        say!(names_or_account_numbers_with),
    )
    .w_full()
}
