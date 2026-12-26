//! A file's screen: its name, Download and its writes behind the title row's control, its path,
//! what it is and how big, then its picture or video, a markdown file, a `.spec.json` screen or a `.schema` record drawn, its text, where a link points,
//! or that it is neither; nearest Expo screen `mobile/app/(tabs)/forge/[repo]/code/[...path].tsx`.
use files_contract::NodeRow;
use view::design::space;

use super::*;
use crate::state::{Opened, name_of};
use crate::ui::file::{screen_key, video_screen};
use crate::ui::picture;
use view::file_preview::Preview;

pub(super) fn file(view: &Files, path: &str, cx: Cx, k: &Kit) -> AnyElement {
    let page = page("files-file", name_of(path).to_owned(), view, cx, k);
    let body = match view.file_at(path) {
        Some(file) => {
            let refusal = view.file_shown().refused();
            let again = refusal.map(|why| refused("files-file", why, cx, k));
            let shown = opened(view, file, cx, k);
            div()
                .flex()
                .flex_col()
                .children(again)
                .child(shown)
                .into_any_element()
        }
        None => match view.file_shown().failed() {
            Some(refusal) => refused("files-file", refusal, cx, k),
            None => waiting("files-file-reading", words::READING_FILE, k),
        },
    };
    let policy = crate::policies::row(view, path, cx, &k.ladder, &k.theme);
    let copied = path_to_copy(view, path, cx, k);
    let scroller = scroller("files-page").children(copied).children(policy);
    page.child(scroller.child(body)).into_any_element()
}

fn opened(view: &Files, file: &Opened, cx: Cx, k: &Kit) -> AnyElement {
    let Some(entry) = file.file() else {
        return gone(&file.path, cx, k);
    };
    let facts = design::section(&k.theme)
        .child(key_value(
            words::KIND,
            words::kind(&entry.node, file.holds(view.shows)),
            k,
        ))
        .child(key_value(
            words::SIZE,
            view::design::byte_size(file.size()),
            k,
        ));
    let page = view.page_link(file);
    let screen = view.drawn_screen(file);
    let schema = view.drawn_schema(file);
    let shown = match (
        &entry.node,
        file.holds(view.shows),
        file.text(),
        page,
        screen,
        schema,
    ) {
        (NodeRow::Symlink { target }, ..) => design::section(&k.theme)
            .child(key_value(words::TARGET, data(target.clone(), k), k))
            .into_any_element(),
        (_, _, _, Some(link), ..) => div()
            .p(space::BLOCK)
            .child(artifact("files-html", link).open().w_full())
            .into_any_element(),
        (_, _, _, _, Some(spec), _) => {
            let screens = view.fences.screens();
            let screen = screens.draw(&screen_key(&file.path), spec, &k.ladder, &k.theme, cx);
            div().p(space::BLOCK).child(screen).into_any_element()
        }
        (.., Some(record)) => div()
            .p(space::BLOCK)
            .child(crate::schemas::draw(
                view, &file.path, record, &k.ladder, &k.theme, cx,
            ))
            .into_any_element(),
        (_, Preview::Picture, ..) if !view.shows_source(&file.path) => div()
            .p(space::BLOCK)
            .child(picture::picture(view, file, cx, k))
            .into_any_element(),
        (_, Preview::Video, ..) => div()
            .p(space::BLOCK)
            .child(video_screen(view, file, cx, k))
            .into_any_element(),
        (_, _, Some(text), ..) => text_block(view, text, file, cx, k),
        (_, _, None, ..) => {
            let download = crate::ui::download("files-not-shown-save", view, &file.path, cx, k);
            let said = words::not_shown(download.is_some());
            div()
                .flex()
                .flex_col()
                .child(quiet("files-not-shown", said, k))
                .children(download.map(|button| div().flex().px(space::BLOCK).child(button)))
                .into_any_element()
        }
    };
    div()
        .flex()
        .flex_col()
        .child(facts)
        .children(shown_as(view, file, cx, k))
        .child(shown)
        .into_any_element()
}

fn shown_as(view: &Files, file: &Opened, cx: Cx, k: &Kit) -> Option<AnyElement> {
    if !view.drawn_beside_its_source(file) {
        return None;
    }
    let path = file.path.as_str();
    let held = path.to_owned();
    let pick = cx.processor(move |view: &mut Files, index: usize, _window, cx| {
        view.show_source(&held, index == 1);
        cx.notify();
    });
    let toggle = design::segmented(
        "files-shown-as",
        words::SHOWN_AS,
        &k.ladder,
        &k.theme,
        Some(usize::from(view.shows_source(path))),
        [
            (ElementId::from("files-preview"), words::SHOW_PREVIEW.into()),
            (ElementId::from("files-code"), words::SHOW_CODE.into()),
        ],
        pick,
    );
    Some(
        div()
            .px(space::BLOCK)
            .pt(space::SM)
            .child(toggle)
            .into_any_element(),
    )
}

// The text in the data face, or a markdown file drawn, and, read only in
// part, how much shows.
fn text_block(view: &Files, text: &str, file: &Opened, cx: Cx, k: &Kit) -> AnyElement {
    let cut = (!file.whole).then(|| {
        div()
            .pb(space::SM)
            .text_type(k.ladder.caption)
            .text_color(k.theme.muted)
            .child(words::cut(file.size()))
    });
    let edit = view.is_edited_in_pages(&file.path).then(|| {
        let path = file.path.clone();
        let edit = cx
            .listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.edit_in_pages(&path, cx));
        div().pb(space::SM).child(
            design::button(
                EDIT_IN_PAGES,
                words::EDIT_IN_PAGES,
                &k.ladder,
                &k.theme,
                edit,
            )
            .small(),
        )
    });
    let shown = match &file.doc {
        Some(doc) => {
            let links = crate::actions::links(&file.path, &view.chain, cx);
            let doc = view.labelled(doc);
            let mut fence = (view.fences).in_document(
                screen_key(&file.path),
                "files-markdown",
                &k.ladder,
                &k.theme,
                cx,
            );
            markdown::phone::markdown(
                "files-markdown",
                &doc,
                &links,
                &mut fence,
                &k.ladder,
                &k.theme,
            )
        }
        None => data(text.to_owned(), k).into_any_element(),
    };
    div()
        .id("files-text")
        .p(space::BLOCK)
        .flex()
        .flex_col()
        .children(edit)
        .children(cut)
        .child(shown)
        .into_any_element()
}

fn gone(path: &str, cx: Cx, k: &Kit) -> AnyElement {
    let said = design::empty_state(
        "files-gone",
        "file-question-mark",
        name_of(path).to_owned(),
        words::GONE,
        &k.ladder,
        &k.theme,
    );
    let path = path.to_owned();
    let open =
        cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.open_folder_of(&path, cx));
    let open = design::button(
        "files-gone-folder",
        words::OPEN_ITS_FOLDER,
        &k.ladder,
        &k.theme,
        open,
    );
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(said)
        .child(open.kind(design::Kind::Outline))
        .into_any_element()
}
