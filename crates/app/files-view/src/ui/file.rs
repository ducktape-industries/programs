//! A file: the path as crumbs, its name over its kind and size, Save and the writes the reader may
//! make to it, then what it holds: its picture or video, a markdown file, a `.spec.json` screen or a `.schema` record
//! drawn, its text, where a link points, or how big it is. Split, the same without the crumbs, beside the folder it is in.
use files_contract::NodeRow;

use super::*;
use crate::state::{Opened, name_of};
use view::file_preview::Preview;

const ZOOM_MIN: f32 = 0.25;
const ZOOM_MAX: f32 = 4.;
const VIDEO_H: Pixels = px(240.);

pub(super) fn screen_key(path: &str) -> String {
    format!("files-screen-{path}")
}

pub(super) fn file(view: &Files, path: &str, cx: Cx, k: &Kit) -> AnyElement {
    div()
        .id("files-file")
        .flex()
        .flex_col()
        .child(crumbs(view, path, cx, k))
        .child(detail(view, path, cx, k))
        .into_any_element()
}

pub(super) fn detail(view: &Files, path: &str, cx: Cx, k: &Kit) -> AnyElement {
    let page = div().id("files-file-detail").flex().flex_col();
    let Some(file) = view.file_at(path) else {
        let waiting = match view.file.failed() {
            Some(refusal) => refused("files-file", refusal, cx, k),
            None => reading("files-file-reading", words::READING_FILE, k),
        };
        return page.child(waiting).into_any_element();
    };
    let Some(entry) = file.file() else {
        return page
            .child(design::empty_state(
                "files-gone",
                "file-question-mark",
                name_of(path).to_owned(),
                words::GONE,
                &k.ladder,
                &k.theme,
            ))
            .into_any_element();
    };
    let refusal = view.file.refused();
    let again = refusal.map(|why| refused("files-file", why, cx, k));
    let under = format!(
        "{} · {}",
        words::kind(&entry.node, file.holds(view.shows)),
        view::design::byte_size(file.size())
    );
    page.child(title("files-file-title", name_of(path), Some(under), k))
        .children(again)
        .children(page_actions(view, cx, k))
        .children(crate::policies::row(view, cx, &k.ladder, &k.theme))
        .children(shown_as(view, file, cx, k))
        .child(body(view, file, &entry.node, cx, k))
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
        shown_choices(),
        pick,
    );
    Some(
        div()
            .px(design::space::BLOCK)
            .pt(design::space::MD)
            .flex()
            .when(k.ladder.touch, Styled::flex_col)
            .child(toggle)
            .into_any_element(),
    )
}

pub(super) fn shown_choices() -> [(ElementId, SharedString); 2] {
    [
        (ElementId::from("files-preview"), words::SHOW_PREVIEW.into()),
        (ElementId::from("files-code"), words::SHOW_CODE.into()),
    ]
}

fn body(view: &Files, file: &Opened, node: &NodeRow, cx: Cx, k: &Kit) -> AnyElement {
    let body = div()
        .id("files-file-body")
        .px(design::space::BLOCK)
        .py(design::space::MD);
    if let NodeRow::Symlink { target } = node {
        return body
            .child(line(words::TARGET, data(target.clone()), k))
            .into_any_element();
    }
    if let Some(link) = view.page_link(file) {
        let page = artifact("files-html", link).open().w_full();
        return body.child(page).into_any_element();
    }
    if file.holds(view.shows) == Preview::Video {
        return body
            .child(video_screen(view, file, cx, k))
            .into_any_element();
    }
    if file.holds(view.shows) == Preview::Picture && !view.shows_source(&file.path) {
        return body.child(picture(view, file, cx, k)).into_any_element();
    }
    let Some(text) = file.text() else {
        return body
            .text_color(k.theme.muted)
            .child(words::not_text(file.size()))
            .into_any_element();
    };
    let cut = (!file.whole).then(|| {
        div()
            .pb(design::space::SM)
            .text_size(design::text::SECONDARY)
            .text_color(k.theme.muted)
            .child(words::cut(file.size()))
    });
    if let Some(spec) = view.drawn_screen(file) {
        let screens = view.fences.screens();
        let screen = screens.draw(&screen_key(&file.path), spec, &k.ladder, &k.theme, cx);
        return body.children(cut).child(screen).into_any_element();
    }
    if let Some(record) = view.drawn_schema(file) {
        let shapes = crate::schemas::draw(view, &file.path, record, &k.ladder, &k.theme, cx);
        return body.child(shapes).into_any_element();
    }
    if let Some(doc) = &file.doc {
        let links = crate::actions::links(&file.path, &view.chain, cx);
        let edit = view.edits_in.runs().then(|| {
            let path = file.path.clone();
            let edit = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
                view.edit_in_pages(&path, cx)
            });
            div().pb(design::space::MD).child(
                design::button(
                    "files-edit-in-pages",
                    words::EDIT_IN_PAGES,
                    &k.ladder,
                    &k.theme,
                    edit,
                )
                .small(),
            )
        });
        return body
            .children(edit)
            .children(cut)
            .child(markdown::desktop::render_blocks(
                "files-markdown",
                &view.labelled(doc),
                &k.theme,
                &links,
                &mut (view.fences).in_document(
                    screen_key(&file.path),
                    "files-markdown",
                    &k.ladder,
                    &k.theme,
                    cx,
                ),
            ))
            .into_any_element();
    }
    body.children(cut)
        .child(
            div()
                .id("files-text")
                .cursor_text()
                .p(design::space::MD)
                .border_1()
                .border_color(k.theme.border)
                .bg(k.theme.surface)
                .font_family(design::fonts::FAMILY_MONO)
                .text_size(design::text::MONO)
                .child(text.to_owned()),
        )
        .into_any_element()
}

pub(super) fn video_screen(view: &Files, file: &Opened, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let quiet = move |sentence: String| {
        design::quiet(sentence, &theme)
            .id("files-video-note")
            .into_any_element()
    };
    let (Some(content), Some(blobs)) = (file.content(), file.chunks.clone()) else {
        return quiet(words::not_text(file.size()));
    };
    if !view.video.is_drawn_here {
        return quiet(words::VIDEO_UNSUPPORTED.to_owned());
    }
    if let Some(sentence) = view.video.refusal(content) {
        let again = cx
            .listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.press_video(content, cx));
        let play = design::button("files-video-again", words::PLAY, &k.ladder, &theme, again);
        return div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(quiet(sentence))
            .child(div().child(play.small()))
            .into_any_element();
    }
    let (piece, paused) = match view.video.paused(content) {
        Some(paused) => ("files-video", paused),
        None => ("files-video-poster", true),
    };
    let heard = cx.listener(move |view: &mut Files, state: &MediaState, _, cx| {
        view.video_state(content, state, cx)
    });
    let press =
        cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.press_video(content, cx));
    let said = words::plays(name_of(&file.path), paused);
    let film = VideoFile {
        name: name_of(&file.path).to_owned(),
        lengths: files_contract::chunk_lengths(file.size(), blobs.len()),
        blobs,
    };
    let screen = design::pressed_row(div().id("files-video-screen"), &k.ladder);
    screen
        .relative()
        .w_full()
        .h(VIDEO_H)
        .bg(theme.surface)
        .cursor_pointer()
        .role(Role::Button)
        .aria_label(said)
        .focusable()
        .on_click(press)
        .child(
            video(piece, film)
                .paused(paused)
                .on_state(heard)
                .size_full(),
        )
        .when(paused, |screen| {
            let plays = design::icon("circle-play", k.ladder.icon).text_color(theme.foreground);
            let middle = div().absolute().inset_0().flex();
            screen.child(middle.items_center().justify_center().child(plays))
        })
        .into_any_element()
}

fn picture(view: &Files, file: &Opened, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let quiet = move |sentence: String| {
        design::quiet(sentence, &theme)
            .id("files-picture-note")
            .into_any_element()
    };
    match words::picture(file) {
        Ok(picture) => {
            let measured = cx.listener(|view: &mut Files, bounds: &Bounds<Pixels>, _, cx| {
                let width: f32 = bounds.size.width.into();
                if view.picture_width != width {
                    view.picture_width = width;
                    cx.notify();
                }
            });
            div()
                .w_full()
                .child(zoom(view, cx, k))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .child(
                            img(picture.clone())
                                .id("files-picture")
                                .w(px(view.picture_width.max(1.) * view.picture_zoom))
                                .object_fit(ObjectFit::Contain)
                                .role(Role::Image)
                                .aria_label(name_of(&file.path).to_owned())
                                .with_fallback(move || quiet(words::NOT_DRAWN.to_owned())),
                        )
                        .child(
                            sensor("files-picture-width", div().size_full())
                                .absolute()
                                .top_0()
                                .left_0()
                                .w_full()
                                .h(px(1.))
                                .on_bounds(measured),
                        ),
                )
                .into_any_element()
        }
        Err(sentence) => design::waiting("files-picture-note", sentence, &theme).into_any_element(),
    }
}

fn zoom(view: &Files, cx: Cx, k: &Kit) -> Div {
    let out = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| {
        view.picture_zoom = (view.picture_zoom / 1.25).max(ZOOM_MIN);
        cx.notify();
    });
    let inside = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| {
        view.picture_zoom = (view.picture_zoom * 1.25).min(ZOOM_MAX);
        cx.notify();
    });
    let fit = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| {
        view.picture_zoom = 1.;
        cx.notify();
    });
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .pb(design::space::MD)
        .child(
            design::button("files-zoom-out", words::ZOOM_OUT, &k.ladder, &k.theme, out)
                .kind(design::Kind::Outline)
                .enabled(view.picture_zoom > ZOOM_MIN),
        )
        .child(
            design::button("files-zoom-in", words::ZOOM_IN, &k.ladder, &k.theme, inside)
                .kind(design::Kind::Outline)
                .enabled(view.picture_zoom < ZOOM_MAX),
        )
        .child(
            design::button("files-zoom-fit", words::FIT_WIDTH, &k.ladder, &k.theme, fit)
                .kind(design::Kind::Quiet),
        )
        .child(format!("{:.0}%", view.picture_zoom * 100.))
}
