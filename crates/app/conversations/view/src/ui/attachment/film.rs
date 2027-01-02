//! A film keeps its name, the hand on its line and its listener's subject wherever it is drawn.
use crate::attach::{Watching, key_of};
use crate::{Conversation, words};
use conversations_contract::message::Attachment;
use view::design::{Ladder, PlayAct, play_line};
use view::prelude::*;
use view::{Div, Video};

pub(super) fn poster(
    id: &str,
    file: &Attachment,
    film: VideoFile,
    cx: &mut Context<Conversation>,
) -> Video {
    let key = key_of(file);
    let heard = cx.listener(move |chat: &mut Conversation, state: &MediaState, _, cx| {
        chat.files_held()
            .update(cx, |files, cx| files.video_state(&key, None, state, cx));
    });
    view::video(format!("{id}/poster"), film)
        .paused(true)
        .on_state(heard)
        .size_full()
}

pub(super) fn player(watching: &Watching, cx: &mut Context<Conversation>) -> Video {
    let key = watching.key.clone();
    let piece = watching.piece();
    let video = view::video(piece.clone(), watching.file.clone());
    let heard = cx.listener(move |chat: &mut Conversation, state: &MediaState, _, cx| {
        let tap = chat.files_held().update(cx, |files, cx| {
            files.video_state(&key, Some(&piece), state, cx)
        });
        if let Some(tap) = tap {
            chat.preview_gallery(tap.files, tap.selected, cx);
        }
    });
    watching.played.of_a_video(video, heard).size_full()
}

pub(super) fn label(file: &Attachment, watching: Option<&Watching>) -> String {
    let playing = watching.is_some_and(|watching| !watching.played.stands());
    let does = if playing { words::PAUSE } else { words::PLAY };
    words::does_to(&does, &file.name)
}

pub(super) fn line_under(
    id: &str,
    watching: &Watching,
    wide: f32,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let does = cx.listener(|chat: &mut Conversation, act: &PlayAct, _, cx| {
        chat.files_held()
            .update(cx, |files, cx| files.play_video(act.clone(), cx))
    });
    let line = play_line(
        format!("{id}/watched"),
        watching.piece(),
        &watching.played,
        does,
    )?;
    line.under(wide, ladder, theme, cx)
}

pub(super) fn enlarge(
    id: &str,
    theme: &Theme,
    ladder: &Ladder,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let side = design::rem(28.);
    let inset = design::hit_reach(side, ladder) + design::space::XXS;
    let hit = design::hit(format!("{id}/full"), side, side, px(1.), ladder)
        .role(Role::Button)
        .aria_label(say!(full_screen))
        .focusable()
        .consumes_click()
        .on_click(press);
    div()
        .absolute()
        .top(inset)
        .right(inset)
        .flex()
        .items_center()
        .justify_center()
        .size(side)
        .rounded_full()
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .text_color(theme.foreground)
        .child(design::icon("maximize-2", design::rem(16.)))
        .child(hit)
}
