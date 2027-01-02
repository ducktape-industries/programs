//! A file: the path as crumbs, its name over its kind and size, Download and the writes the reader may
//! make to it, then what it holds: its picture or video, a markdown file, a `.spec.json` screen or a `.schema` record
//! drawn, its text, where a link points, or how big it is. Split, it stands beside the list it was opened from.
//! A page has its name and what is done with it on one line, and all the room below.
use std::sync::Arc;

use files_contract::NodeRow;

use super::*;
use crate::code::Code;
use crate::state::{Opened, name_of};
use view::file_preview::Preview;
use view::methods::SaveFile;

const VIDEO_H: Pixels = px(240.);
const COPIED_CODE: &str = "files-copy-code";

pub(super) fn screen_key(path: &str) -> String {
    format!("files-screen-{path}")
}

/// The room a file is read in, `id`: its head and what it holds in one scroll. A page takes what its
/// head leaves and scrolls by itself, so what it pins to its edges stays there and its bar takes the
/// place of the room's own; its code has the same room, and the head does not move between the two.
pub(super) fn room(
    id: &'static str,
    (view, path): (&Files, &str),
    scroll: Option<&view::ScrollHandle>,
    cx: Cx,
    k: &Kit,
) -> Stateful<Div> {
    let page = view.file_at(path).filter(|file| view.is_a_page(file));
    let Some((page, entry)) = page.and_then(|page| Some((page, page.file()?))) else {
        return tracked(scrolled(id, file(view, path, cx, k)), scroll);
    };
    let holds = match (view.page_link(page), view.code_shown(page)) {
        (Some(link), _) => {
            let page = artifact("files-html", link).open().min_h_full();
            let page = page.mr(-design::bar_room(k.ladder.touch));
            let room = filling("files-page-room").overflow_y_scroll().child(page);
            tracked(room, scroll).into_any_element()
        }
        (None, Some(code)) => code_rows(view, code, k),
        (None, None) => {
            let says = body(view, page, &entry.node, cx, k).into_any_element();
            tracked(scrolled("files-page-room", says), scroll).into_any_element()
        }
    };
    filling(id)
        .flex()
        .flex_col()
        .child(page_head(view, page, &entry.node, cx, k).flex_none())
        .child(holds)
}

fn code_rows(view: &Files, code: &Arc<Code>, k: &Kit) -> AnyElement {
    let (code, theme) = (code.clone(), k.theme);
    let rows = view.code_rows(code.parts());
    let row = move |at: usize, _: &mut Window, _: &mut App| {
        let (is_first, is_last) = (at == 0, at + 1 == code.parts());
        let part = boxed(data(code.part(at).to_owned()), &theme)
            .cursor_text()
            .px(design::space::MD)
            .border_x_1()
            .when(is_first, |part| part.pt(design::space::MD).border_t_1())
            .when(is_last, |part| part.pb(design::space::MD).border_b_1());
        div()
            .px(design::space::BLOCK)
            .when(is_first, |row| row.pt(design::space::MD))
            .when(is_last, |row| row.pb(design::space::MD))
            .child(part)
            .into_any_element()
    };
    list("files-text", rows, row)
        .flex_1()
        .min_h(px(0.))
        .into_any_element()
}

fn boxed(text: Div, theme: &Theme) -> Div {
    text.border_color(theme.border).bg(theme.surface)
}

fn tracked(room: Stateful<Div>, scroll: Option<&view::ScrollHandle>) -> Stateful<Div> {
    room.when_some(scroll, |room, scroll| room.track_scroll(scroll))
}

fn page_head(view: &Files, file: &Opened, node: &NodeRow, cx: Cx, k: &Kit) -> Stateful<Div> {
    let path = file.path.as_str();
    let controls = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .children(shown_as(view, file, cx, k))
        .children(action_buttons(view, path, cx, k));
    let named = named(
        "files-file-title",
        name_of(path),
        Some(facts(view, file, node)),
        k,
    );
    div()
        .id("files-file")
        .flex()
        .flex_col()
        .child(crumbs(view, path, cx, k))
        .children(read_again(view, cx, k))
        .child(design::section(&k.theme).child(design::section_bar(named, controls)))
        .children(crate::outside::line(view, cx, k))
        .children(crate::policies::row(view, path, cx, &k.ladder, &k.theme))
}

fn facts(view: &Files, file: &Opened, node: &NodeRow) -> String {
    let kind = words::opened_kind(node, file.holds(view.shows)).to_owned();
    let size = match node {
        NodeRow::Symlink { .. } => None,
        _ => Some(view::design::byte_size(file.size())),
    };
    let changed = file.changed.as_ref().map(|commit| {
        let author = words::author(&commit.author, view.accounts.names());
        words::changed(&author, commit.time)
    });
    let facts: Vec<String> = [Some(kind), size, changed].into_iter().flatten().collect();
    facts.join(" · ")
}

fn read_again(view: &Files, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let refusal = view.file_shown().refused();
    refusal.map(|why| refused("files-file", why, cx, k))
}

fn file(view: &Files, path: &str, cx: Cx, k: &Kit) -> AnyElement {
    let page = div()
        .id("files-file")
        .flex()
        .flex_col()
        .child(crumbs(view, path, cx, k));
    let Some(file) = view.file_at(path) else {
        let waiting = match view.file_shown().failed() {
            Some(refusal) => refused("files-file", refusal, cx, k),
            None => to_come::file(k),
        };
        return page.child(waiting).into_any_element();
    };
    let Some(entry) = file.file() else {
        return page
            .child(design::empty_state(
                "files-gone",
                "file-question-mark",
                name_of(path).to_owned(),
                say!(nothing_is_at_this_path),
                &k.ladder,
                &k.theme,
            ))
            .into_any_element();
    };
    let under = facts(view, file, &entry.node);
    let shown_as = shown_as(view, file, cx, k);
    page.child(title("files-file-title", name_of(path), Some(under), k))
        .children(crate::sealing::file_readers(file, k))
        .children(read_again(view, cx, k))
        .children(actions(view, path, cx, k))
        .children(crate::outside::line(view, cx, k))
        .children(crate::policies::row(view, path, cx, &k.ladder, &k.theme))
        .children(shown_as.map(|shown| shown.px(design::space::BLOCK).pt(design::space::MD)))
        .child(body(view, file, &entry.node, cx, k))
        .into_any_element()
}

fn body(view: &Files, file: &Opened, node: &NodeRow, cx: Cx, k: &Kit) -> Stateful<Div> {
    div()
        .id("files-file-body")
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .children(held(view, file, node, cx, k))
}

/// Preview and Code, of a file drawn as something else than its text, and Copy code while its code shows.
pub(super) fn shown_as(view: &Files, file: &Opened, cx: Cx, k: &Kit) -> Option<Div> {
    if !view.drawn_beside_its_source(file) {
        return None;
    }
    let held = file.path.clone();
    let pick = cx.processor(move |view: &mut Files, index: usize, _window, cx| {
        view.pick_source(&held, index == 1, cx)
    });
    let is_code = view.shows_source(&file.path);
    let toggle = design::segmented(
        "files-shown-as",
        say!(show_page_or_its_code),
        &k.ladder,
        &k.theme,
        Some(usize::from(is_code)),
        [
            (ElementId::from("files-preview"), say!(preview).into()),
            (ElementId::from("files-code"), say!(code).into()),
        ],
        pick,
    );
    let has_all_the_code = is_code & !file.text_is_cut();
    let shown = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .children(has_all_the_code.then(|| copies_the_code(view, &file.path, cx, k)));
    let toggle = div().when(k.ladder.touch, Styled::flex_1).child(toggle);
    Some(shown.child(toggle))
}

fn copies_the_code(view: &Files, path: &str, cx: Cx, k: &Kit) -> AnyElement {
    let copied = format!("{COPIED_CODE}:{path}");
    let answer = view.answers.of(&copied, cx);
    let path = path.to_owned();
    let copy = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
        let code = view.file_at(&path).and_then(Opened::text);
        if let Some(code) = code.map(str::to_owned) {
            design::copies(code, copied.clone(), |view| &mut view.answers, cx)
        }
    });
    design::icon_button(
        COPIED_CODE,
        design::done_icon("copy", say!(copied), answer, k.ladder.icon_row, &k.theme),
        say!(copy_code),
        &k.ladder,
        &k.theme,
        copy,
    )
    .into_any_element()
}

/// What the file holds, with no room around it.
pub(crate) fn held(
    view: &Files,
    file: &Opened,
    node: &NodeRow,
    cx: Cx,
    k: &Kit,
) -> Vec<AnyElement> {
    if let NodeRow::Symlink { target } = node {
        let points_to = line(say!(points_to), data(target.clone()), k);
        let why = div()
            .pt(design::space::SM)
            .text_color(k.theme.muted)
            .child(say!(nothing_is_there));
        return vec![points_to.into_any_element(), why.into_any_element()];
    }
    if let Some(link) = view.page_link(file) {
        let page = artifact("files-html", link).open().w_full();
        return vec![page.into_any_element()];
    }
    if file.holds(view.shows) == Preview::Video {
        return vec![video_screen(view, file, cx, k)];
    }
    if file.holds(view.shows) == Preview::Picture && !view.shows_source(&file.path) {
        return vec![picture::picture(view, file, cx, k)];
    }
    let Some(text) = file.text() else {
        let said = words::not_shown(view.file_to_save(&file.path).is_some());
        let said = div().text_color(k.theme.muted).child(said);
        let save = (view.in_a_card)
            .then(|| download("files-not-shown-save", view, &file.path, cx, k))
            .flatten();
        let save = save.map(|save| div().pt(design::space::SM).flex().child(save));
        let save = save.map(IntoElement::into_any_element);
        return [said.into_any_element()].into_iter().chain(save).collect();
    };
    let cut = file.text_is_cut().then(|| {
        div()
            .pb(design::space::SM)
            .text_type(design::text::SECONDARY)
            .text_color(k.theme.muted)
            .child(words::cut(file.size()))
            .into_any_element()
    });
    if let Some(spec) = view.drawn_screen(file) {
        let screens = view.fences.screens();
        let screen = screens.draw(&screen_key(&file.path), spec, &k.ladder, &k.theme, cx);
        return cut.into_iter().chain([screen.into_any_element()]).collect();
    }
    if let Some(record) = view.drawn_schema(file) {
        let shapes = crate::schemas::draw(view, &file.path, record, &k.ladder, &k.theme, cx);
        return vec![shapes.into_any_element()];
    }
    let words = match &file.doc {
        Some(doc) => {
            let links = crate::actions::links(&file.path, &view.chain, cx);
            markdown::desktop::render_blocks(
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
            )
            .into_any_element()
        }
        None => data(text.to_owned())
            .cursor_text()
            .when(!view.in_a_card, |text| {
                boxed(text, &k.theme).p(design::space::MD).border_1()
            })
            .id("files-text")
            .into_any_element(),
    };
    cut.into_iter().chain([words]).collect()
}

pub(super) fn video_screen(view: &Files, file: &Opened, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let quiet = move |sentence: String| {
        design::quiet(sentence, &theme)
            .id("files-video-note")
            .into_any_element()
    };
    let (Some(content), Some(blobs)) = (file.content(), file.chunks.clone()) else {
        return quiet(words::not_shown(false).to_owned());
    };
    if !view.video.is_drawn_here {
        return quiet(say!(this_device_doesnt_play_videos).to_owned());
    }
    let handed = SaveFile {
        name: name_of(&file.path).to_owned(),
        blobs: blobs.clone(),
    };
    let opening = view.video.is_opening(content).then(|| {
        let said = div().id("said").child(say!(opening));
        div()
            .id("files-video-opening")
            .child(design::spinner_after(said, &theme))
    });
    if let Some(sentence) = view.video.refusal(content) {
        let handed = handed.clone();
        let again = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
            view.press_video(handed.clone(), content, cx)
        });
        let play = design::button("files-video-again", say!(play), &k.ladder, &theme, again);
        return div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(quiet(sentence))
            .child(div().flex().child(play.small()))
            .children(opening)
            .into_any_element();
    }
    let (piece, played) = match view.video.watched(content) {
        Some(played) => ("files-video", played.clone()),
        None => ("files-video-poster", design::Played::standing()),
    };
    let stands = played.stands();
    let of_player = view.video.watched(content).is_some();
    let heard = cx.listener(move |view: &mut Files, state: &MediaState, _, cx| {
        view.video_state(content, of_player, state, cx)
    });
    let press = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
        view.press_video(handed.clone(), content, cx)
    });
    let said = words::plays(name_of(&file.path), stands);
    let film = VideoFile {
        name: name_of(&file.path).to_owned(),
        lengths: files_contract::chunk_lengths(file.size(), blobs.len()),
        blobs,
    };
    let does = cx.listener(move |view: &mut Files, act: &design::PlayAct, _, cx| {
        view.play_video(content, act.clone(), cx)
    });
    let line = design::play_line("files-video-line", piece, &played, does);
    let line = line.and_then(|line| how_far(view, line, f32::INFINITY, cx, k));
    let screen = design::pressed_row(div().id("files-video-screen"), &k.ladder);
    let screen = screen
        .relative()
        .w_full()
        .h(VIDEO_H)
        .bg(theme.surface)
        .role(Role::Button)
        .aria_label(said)
        .focusable()
        .on_click(press)
        .child(played.of_a_video(video(piece, film), heard).size_full())
        .when(stands, |screen| screen.child(play_mark(k)));
    div()
        .relative()
        .w_full()
        .child(screen)
        .children(line)
        .children(opening)
        .into_any_element()
}

/// The mark over a video that stands, saying a press plays it: its glyph on a ground of its own,
/// since the picture under it may be any colour.
fn play_mark(k: &Kit) -> Div {
    let disc = div()
        .flex()
        .items_center()
        .justify_center()
        .size(design::rem(40.))
        .rounded_full()
        .border_1()
        .border_color(k.theme.border_strong)
        .bg(k.theme.background)
        .text_color(k.theme.foreground)
        .child(design::icon("play", k.ladder.icon));
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(disc)
}

/// How far what a file's page shows has played: a row of its own on the page, and in a card a line that
/// hangs from it and takes no room.
pub(super) fn how_far(
    view: &Files,
    line: design::PlayLine<'_>,
    wide: f32,
    cx: Cx,
    k: &Kit,
) -> Option<AnyElement> {
    if view.in_a_card {
        return line.under(wide, &k.ladder, &k.theme, cx);
    }
    let row = line.in_a_row(&k.ladder, &k.theme);
    let row = div().flex().w_full().pt(design::space::XS).child(row);
    Some(row.into_any_element())
}

#[cfg(test)]
mod play_mark_tests {
    use super::*;

    #[test]
    fn the_play_mark_stands_on_a_ground_of_its_own() {
        for theme in [Theme::light(), Theme::dark()] {
            let k = Kit {
                theme,
                ladder: view::design::POINTER,
            };
            let (node, styles, _) = view::testing::lower::<(), _>(|_| play_mark(&k));
            let disc = &styles[node.children()[0].style().expect("a styled node")];
            assert_eq!(disc.background, Some(theme.background.into()));
            assert_eq!(disc.text.color, Some(theme.foreground));
        }
    }
}
