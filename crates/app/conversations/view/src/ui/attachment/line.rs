//! A message's pictures and videos in one line, each in its own shape at one height, so a message
//! stays low however many it carries: a finger, a wheel or the arrow keys move the line sideways,
//! and a tap plays a video in its tile.
use super::{film, gallery::played};
use crate::attach::line::{FILM, HIGH, Strip, wide};
use crate::attach::{Drawing, Place, Tile, Watching, key_of};
use crate::pressed_on::{Holder, PressedOn};
use crate::ui::message::Whose;
use crate::{Conversation, words};
use conversations_contract::message::Attachment;
use gallery_view::PicturePlace;
use std::rc::Rc;
use view::Keystroke;
use view::design::Ladder;
use view::prelude::*;

#[derive(Clone)]
struct Line {
    id: String,
    strip: Strip,
    files: Rc<[Attachment]>,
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
        strip: Strip {
            pane: whose.pane,
            name: whose.place(&id),
            scroll: ScrollHandle::new(),
        },
        id,
        files: files.iter().map(|file| (*file).clone()).collect(),
    };
    let tiles: Vec<_> = (0..files.len())
        .map(|at| tile(chat, &line, at, whose.holder, cx, theme, ladder))
        .collect();
    let pictures = div()
        .flex()
        .flex_none()
        .gap(design::space::XXS)
        .children(tiles);
    div()
        .id(line.strip.name)
        .max_w_full()
        .flex()
        .overflow_x_scroll()
        .track_scroll(&line.strip.scroll)
        .child(pictures)
        .into_any_element()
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
            let (from, files) = ((line.id.clone(), holder), line.files.to_vec());
            chat.see(from, files, at, Some(line.strip.clone()), touch, cx)
        })
    };
    let steps = {
        let line = line.clone();
        cx.listener(move |chat, event: &KeyDownEvent, window, cx| {
            let Some(beside) = line.beside(at, &event.keystroke) else {
                return;
            };
            window.focus_path([line.strip.name.clone(), line.tile(beside)]);
            chat.slide_line(&line.strip, &line.files, beside);
            cx.notify();
        })
    };
    let is_opening = chat.is_opening(file);
    let note = is_opening.then(|| super::opening(&line.tile(at), theme, ladder));
    let drawing = chat.drawing(file);
    let is_picture = drawing.is_some();
    let files = chat.files();
    let started = files.started_here(&key_of(file), &line.strip.origin(at));
    let wide = wide(
        drawing.as_ref().map(|drawing| drawing.size),
        started.is_some(),
    );
    let stands = match started {
        Some(_) => Tile::NoPicture,
        None => files.tile(file),
    };
    let state = stands.said().filter(|_| !is_picture);
    let is_coming = !opens && !matches!(stands, Tile::Missing | Tile::Failed);
    let heard = match touch && files.can_watch(file) {
        true => film::label(file, started),
        false => words::with_state(&words::open(&file.name), state.as_deref()),
    };
    let playing = started.filter(|watching| watching.at == Place::Card);
    let shown = match (drawing, playing) {
        (Some(drawing), _) => pictured(chat, line, at, drawing, theme),
        (None, Some(watching)) => div()
            .relative()
            .size_full()
            .child(film::player(watching, cx))
            .when(watching.played.stands(), |screen| {
                screen.child(played(ladder, theme))
            })
            .into_any_element(),
        (None, None) if started.is_some() => div().size_full().into_any_element(),
        (None, None) => shown(line, at, stands, cx, theme, ladder),
    };
    let tile = div()
        .id(line.tile(at))
        .when_some(super::link_to(chat, file), |tile, address| {
            tile.resource(address)
        })
        .relative()
        .flex_none()
        .w(px(wide))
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
        .when(is_opening || is_coming, |tile| tile.aria_busy(true))
        .when(opens, |tile| tile.consumes_click().on_click(open))
        .child(shown)
        .children(note);
    let tile = match holder.filter(|_| chat.opens_over()) {
        Some(holder) => {
            let picture = PressedOn::Picture((file.path.clone(), file.snapshot));
            crate::pressed_on::opens_its_menu(tile, picture, holder, touch, cx).into_any_element()
        }
        None => tile.into_any_element(),
    };
    match playing {
        Some(watching) => with_controls(chat, line, (at, tile), watching, cx, theme, ladder),
        None => tile,
    }
}

fn pictured(
    chat: &Conversation,
    line: &Line,
    at: usize,
    drawing: Drawing,
    theme: &Theme,
) -> AnyElement {
    let size = (wide(Some(drawing.size), false), HIGH);
    let name = line.files[at].name.clone();
    let drawn = super::drawn(drawing.from, size, || ObjectFit::Cover, name, *theme);
    let place = PicturePlace {
        files: &line.id,
        which: at as u64,
    };
    let place = place.holds(chat.picture_up().map(|up| up.place()));
    let key = format!("{}/picture", line.tile(at));
    super::standing(key, place, drawn, size, theme).into_any_element()
}

fn with_controls(
    chat: &Conversation,
    line: &Line,
    (at, tile): (usize, AnyElement),
    watching: &Watching,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = line.tile(at);
    let enlarge = chat.opens_over().then(|| {
        let line = line.clone();
        let press = cx.listener(move |chat, _: &ClickEvent, _, cx| {
            chat.enlarge_video(
                line.id.clone(),
                line.files.to_vec(),
                at,
                Some(line.strip.clone()),
                cx,
            )
        });
        film::enlarge(&id, theme, ladder, press)
    });
    let bar = film::line_under(&id, watching, FILM, cx, theme, ladder).map(|bar| {
        div()
            .absolute()
            .left_0()
            .right_0()
            .top_0()
            .bottom(ladder.hit * 0.5)
            .child(bar)
    });
    div()
        .relative()
        .flex_none()
        .w(px(FILM))
        .h(px(HIGH))
        .overflow_hidden()
        .child(tile)
        .children(bar)
        .children(enlarge)
        .into_any_element()
}

fn shown(
    line: &Line,
    at: usize,
    stands: Tile,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let file = &line.files[at];
    let key = line.tile(at);
    let said = |status: String| {
        div()
            .w_full()
            .px(design::space::SM)
            .flex()
            .flex_col()
            .items_center()
            .child(div().max_w_full().truncate().child(file.name.clone()))
            .child(div().child(status))
            .into_any_element()
    };
    match stands {
        Tile::Video(poster) => {
            let still = film::poster(&key, file, poster, cx).object_fit(ObjectFit::Cover);
            div()
                .relative()
                .size_full()
                .child(still)
                .child(played(ladder, theme))
                .into_any_element()
        }
        Tile::Opening => design::reading("opening", words::OPENING, theme).into_any_element(),
        Tile::Missing => said(words::FILE_MISSING.to_owned()),
        Tile::Failed => said(words::FILE_FAILED.to_owned()),
        Tile::NoPicture => said(words::size(file.size)),
    }
}
