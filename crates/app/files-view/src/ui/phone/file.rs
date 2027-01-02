//! A file's screen: its name, Download and its writes behind the title row's control, its path,
//! what it is and how big, then its picture or video, a markdown file, a `.spec.json` screen or a `.schema` record drawn, its text, where a link points,
//! or that it is neither; nearest Expo screen `mobile/app/(tabs)/forge/[repo]/code/[...path].tsx`.
use std::sync::Arc;

use files_contract::NodeRow;
use view::Div;
use view::design::space;

use super::*;
use crate::code::Code;
use crate::state::{Opened, name_of};
use crate::ui::file::{screen_key, shown_as, video_screen};
use crate::ui::picture;
use view::file_preview::Preview;

pub(super) fn file(view: &Files, path: &str, cx: Cx, k: &Kit) -> AnyElement {
    let page = page("files-file", name_of(path).to_owned(), view, cx, k);
    let file = view.file_at(path);
    if let Some(code) = file.and_then(|file| view.code_shown(file)) {
        let rows = code_rows(view, path, code, cx, k);
        return page.child(rows).into_any_element();
    }
    let body = match file {
        Some(file) => opened(view, file, cx, k),
        None => match view.file_shown().failed() {
            Some(refusal) => refused("files-file", refusal, cx, k),
            None => to_come::file(k),
        },
    };
    let over = over(view, path, cx, k);
    page.child(scroller("files-page").child(over).child(body))
        .into_any_element()
}

/// The rows of a page's code read whole: all that stands over it, then each of its parts.
fn code_rows(view: &Files, path: &str, code: &Arc<Code>, cx: Cx, k: &Kit) -> List {
    let (path, code, k) = (path.to_owned(), code.clone(), *k);
    let rows = view.code_rows(code.parts() + 1);
    let row = cx.processor(move |view: &mut Files, at: usize, _, cx| {
        let Some(part) = at.checked_sub(1) else {
            let over = over(view, &path, cx, &k).pb(design::space::BLOCK);
            return over.into_any_element();
        };
        data(code.part(part).to_owned(), &k)
            .px(design::space::BLOCK)
            .when(at == code.parts(), |last| last.pb(design::space::BLOCK))
            .into_any_element()
    });
    list("files-page", rows, row).flex_1().min_h(px(0.))
}

/// What stands over what a file holds: its path, who can edit it, what it is and how it is shown.
fn over(view: &Files, path: &str, cx: Cx, k: &Kit) -> Div {
    let file = view.file_at(path);
    let refusal = file.and_then(|_| view.file_shown().refused());
    let over = div()
        .flex()
        .flex_col()
        .children(path_to_copy(view, path, cx, k))
        .children(file.and_then(|file| crate::sealing::file_readers(file, k)))
        .children(crate::outside::line(view, cx, k))
        .children(crate::policies::row(view, path, cx, &k.ladder, &k.theme))
        .children(refusal.map(|why| refused("files-file", why, cx, k)));
    let Some((file, entry)) = file.and_then(|file| Some((file, file.file()?))) else {
        return over;
    };
    let kind = words::opened_kind(&entry.node, file.holds(view.shows));
    let size = match entry.node {
        NodeRow::Symlink { .. } => None,
        _ => Some(view::design::byte_size(file.size())),
    };
    let changed = file.changed.as_ref().map(|commit| {
        let author = words::author(&commit.author, view.accounts.names());
        words::byline(author, commit.time)
    });
    let facts = design::section(&k.theme)
        .child(key_value(say!(kind), kind, k))
        .children(size.map(|size| key_value(say!(size), size, k)))
        .children(changed.map(|changed| key_value(say!(last_change), changed, k)));
    let shown_as = shown_as(view, file, cx, k);
    over.child(facts)
        .children(shown_as.map(|shown| shown.px(design::space::BLOCK).pt(space::SM)))
}

fn opened(view: &Files, file: &Opened, cx: Cx, k: &Kit) -> AnyElement {
    let Some(entry) = file.file() else {
        return gone(&file.path, cx, k);
    };
    let held = held(view, file, &entry.node, cx, k);
    let shown = match &entry.node {
        NodeRow::Symlink { .. } => design::section(&k.theme).child(held),
        _ => div().p(space::BLOCK).child(held),
    };
    shown.into_any_element()
}

/// What the file holds, with no room around it.
pub(crate) fn held(view: &Files, file: &Opened, node: &NodeRow, cx: Cx, k: &Kit) -> AnyElement {
    if let NodeRow::Symlink { target } = node {
        let why = div()
            .px(space::BLOCK)
            .py(space::SM)
            .text_type(k.ladder.secondary)
            .text_color(k.theme.muted)
            .child(say!(nothing_is_there));
        return div()
            .flex()
            .flex_col()
            .child(key_value(say!(points_to), data(target.clone(), k), k))
            .child(why)
            .into_any_element();
    }
    if let Some(link) = view.page_link(file) {
        return (artifact("files-html", link).open().w_full()).into_any_element();
    }
    if let Some(spec) = view.drawn_screen(file) {
        let screens = view.fences.screens();
        let screen = screens.draw(&screen_key(&file.path), spec, &k.ladder, &k.theme, cx);
        return screen.into_any_element();
    }
    if let Some(record) = view.drawn_schema(file) {
        let shapes = crate::schemas::draw(view, &file.path, record, &k.ladder, &k.theme, cx);
        return shapes.into_any_element();
    }
    match (file.holds(view.shows), file.text()) {
        (Preview::Picture, _) if !view.shows_source(&file.path) => {
            picture::picture(view, file, cx, k)
        }
        (Preview::Video, _) => video_screen(view, file, cx, k),
        (_, Some(text)) => text_block(view, text, file, cx, k),
        (_, None) => {
            let download = crate::ui::download("files-not-shown-save", view, &file.path, cx, k);
            let said = words::not_shown(download.is_some());
            div()
                .flex()
                .flex_col()
                .gap(space::BLOCK)
                .child(
                    div()
                        .id("files-not-shown")
                        .text_type(k.ladder.secondary)
                        .text_color(k.theme.muted)
                        .child(said),
                )
                .children(download.map(|button| div().flex().child(button)))
                .into_any_element()
        }
    }
}

// The text in the data face, or a markdown file drawn, and, read only in
// part, how much shows.
fn text_block(view: &Files, text: &str, file: &Opened, cx: Cx, k: &Kit) -> AnyElement {
    let cut = file.text_is_cut().then(|| {
        div()
            .pb(space::SM)
            .text_type(k.ladder.secondary)
            .text_color(k.theme.muted)
            .child(words::cut(file.size()))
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
        .flex()
        .flex_col()
        .children(cut)
        .child(shown)
        .into_any_element()
}

fn gone(path: &str, cx: Cx, k: &Kit) -> AnyElement {
    let said = design::empty_state(
        "files-gone",
        "file-question-mark",
        name_of(path).to_owned(),
        say!(nothing_is_at_this_path),
        &k.ladder,
        &k.theme,
    );
    let path = path.to_owned();
    let open =
        cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.open_folder_of(&path, cx));
    let open = design::button(
        "files-gone-folder",
        say!(open_folder_it_was_in),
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
