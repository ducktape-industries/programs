//! A message's pictures and videos in one line, each in its own shape at one height, so a message
//! stays low however many it carries: a finger, a wheel or the arrow keys move the line sideways,
//! and a press opens the one pressed among the rest.
use super::gallery::played;
use crate::attach::gallery::PicturePlace;
use crate::attach::line::{HIGH, wide};
use crate::attach::{Place, Tile};
use crate::copy_picture::Holder;
use crate::ui::message::Whose;
use crate::ui::phone::lifted;
use crate::{Conversation, words};
use conversations_contract::message::Attachment;
use std::rc::Rc;
use view::Keystroke;
use view::design::Ladder;
use view::prelude::*;

#[derive(Clone)]
struct Line {
    id: String,
    scroller: String,
    files: Rc<[Attachment]>,
    scroll: ScrollHandle,
}

impl Line {
    fn tile(&self, at: usize) -> String {
        format!("{}/{at}", self.id)
    }

    fn beside(&self, at: usize, key: &Keystroke) -> Option<usize> {
        let beside = match key.key.as_str() {
            "left" => at.checked_sub(1),
            "right" => Some(at + 1),
            _ => None,
        };
        beside.filter(|beside| *beside < self.files.len())
    }
}

pub(crate) fn view(
    chat: &Conversation,
    id: String,
    files: &[&Attachment],
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let line = Line {
        scroller: whose.place(&id),
        id,
        files: files.iter().map(|file| (*file).clone()).collect(),
        scroll: ScrollHandle::new(),
    };
    let tiles: Vec<_> = (0..files.len())
        .map(|at| tile(chat, &line, at, whose.holder, cx, theme, ladder))
        .collect();
    let pictures = div()
        .relative()
        .flex()
        .flex_none()
        .gap(design::space::XXS)
        .children(tiles);
    let stands = div().relative().max_w_full();
    if let Some(moved_by) = whose.pictures_moved_by {
        let held_still = stands
            .flex()
            .overflow_hidden()
            .child(pictures.left(moved_by));
        return held_still.into_any_element();
    }
    let heard = lifted::line_heard(chat, whose.holder, cx);
    let (edge, begins) = heard.unzip();
    let moves = div()
        .id(line.scroller)
        .max_w_full()
        .flex()
        .overflow_x_scroll()
        .track_scroll(&line.scroll)
        .child(pictures.children(begins));
    stands.child(moves).children(edge).into_any_element()
}

fn tile(
    chat: &Conversation,
    line: &Line,
    at: usize,
    holder: Option<Holder>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let file = &line.files[at];
    let touch = ladder.touch;
    let opens = chat.opens(&line.files, at, touch);
    let open = {
        let line = line.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| {
            let (from, files) = (line.id.clone(), line.files.to_vec());
            chat.see(from, files, at, Some(line.scroll.clone()), touch, cx)
        })
    };
    let steps = {
        let line = line.clone();
        cx.listener(move |chat, event: &KeyDownEvent, window, cx| {
            let Some(beside) = line.beside(at, &event.keystroke) else {
                return;
            };
            window.focus_path([line.scroller.clone(), line.tile(beside)]);
            chat.slide_line(&line.scroll, &line.files, beside);
            cx.notify();
        })
    };
    let shows = chat.files().tile(file);
    let is_picture = matches!(shows, Tile::Picture(_));
    let heard = words::with_state(&words::open(&file.name), shows.said());
    let tile = div()
        .id(line.tile(at))
        .flex_none()
        .w(px(chat.files().wide_in_line(file)))
        .h(px(HIGH))
        .flex()
        .items_center()
        .justify_center()
        .when(!is_picture, |tile| tile.bg(theme.surface))
        .overflow_hidden()
        .role(Role::Button)
        .aria_label(heard)
        .focusable()
        .tab_stop(at == 0 || touch)
        .focus_visible(|style| style.border_2().border_color(theme.accent))
        .on_key_down(steps)
        .consumes_keys(["left", "right"])
        .when(!opens, |tile| tile.aria_busy(true))
        .when(opens, |tile| tile.consumes_click().on_click(open))
        .child(shown(chat, line, at, shows, cx, theme, ladder));
    match holder {
        Some(holder) => {
            let picture = (file.path.clone(), file.snapshot);
            crate::copy_picture::opens_its_menu(tile, picture, holder, touch, cx).into_any_element()
        }
        None => tile.into_any_element(),
    }
}

fn shown(
    chat: &Conversation,
    line: &Line,
    at: usize,
    shows: Tile,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let file = &line.files[at];
    let key = line.tile(at);
    let named = |status: AnyElement| {
        div()
            .w_full()
            .px(design::space::SM)
            .flex()
            .flex_col()
            .items_center()
            .child(div().max_w_full().truncate().child(file.name.clone()))
            .child(status)
            .into_any_element()
    };
    let said = |status: String| named(div().child(status).into_any_element());
    match shows {
        Tile::Picture(picture) => {
            let size = (wide(Some(picture.size)), HIGH);
            let drawn = super::drawn(&picture, size, file.name.clone(), *theme);
            let place = PicturePlace {
                files: &line.id,
                at,
            };
            let drawn = drawn.object_fit(ObjectFit::Cover);
            super::standing(chat, format!("{key}/picture"), place, drawn, size, theme)
                .into_any_element()
        }
        Tile::Video(poster) => {
            let video = (file.path.clone(), file.snapshot);
            let heard = cx.listener(move |chat: &mut Conversation, state: &MediaState, _, cx| {
                chat.files_held().update(cx, |files, cx| {
                    files.video_state(&video, Place::Card, state, cx)
                })
            });
            let still = view::video(ElementId::Name(format!("{key}/poster").into()), poster)
                .paused(true)
                .on_state(heard)
                .size_full()
                .object_fit(ObjectFit::Cover);
            div()
                .relative()
                .size_full()
                .child(still)
                .child(played(ladder, theme))
                .into_any_element()
        }
        Tile::Opening => {
            let opening = div().id("opening").child(words::OPENING);
            named(design::spinner_after(opening, theme).into_any_element())
        }
        Tile::Missing => said(words::FILE_MISSING.to_owned()),
        Tile::Failed => said(words::FILE_FAILED.to_owned()),
        Tile::NoPicture => said(words::size(file.size)),
    }
}
