//! A file a message carries, as both designs draw it: the picture itself (a click opens it whole
//! over the room, a phone's tap in the system's viewer), else a row with its name, Save
//! (`file.save`) and its size once read, under a video's paused first picture where the host plays it.
pub(crate) mod gallery;

use conversations::message::Attachment;
use view::Img;
use view::design::Ladder;
use view::prelude::*;

use super::INSET;
use super::button;
use crate::attach::{Enlarged, Picture, Unread, Watching};
use crate::copy_picture::Holder;
use crate::{Conversation, words};

pub(crate) const FILE_W: Pixels = px(360.);
pub(crate) const PICTURE_H: Pixels = px(240.);
const WHOLE: &str = "chat-picture";
pub(crate) const WHOLE_OVERLAY: &str = "chat-picture-overlay";

fn fitted(image: Img, size: (u32, u32), room: (f32, f32)) -> Img {
    let (width, height) = view::picture::fit(size, room);
    image
        .w(px(width))
        .h(px(height))
        .flex_none()
        .object_fit(ObjectFit::Contain)
}

pub(crate) fn drawn(picture: &Picture, room: (f32, f32), name: String, theme: Theme) -> Img {
    fitted(blob_img(picture.blobs.clone()), picture.size, room)
        .with_loading(move || div().size_full().bg(theme.surface).into_any_element())
        .with_fallback(move || design::quiet(name.clone(), &theme).into_any_element())
}

pub(crate) fn view(
    chat: &Conversation,
    id: String,
    file: &Attachment,
    holder: Option<Holder>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let key = (file.path.clone(), file.snapshot);
    let shown = chat.shown_files.get(&key);
    if let Some(picture) = shown.and_then(|shown| shown.picture.as_ref()) {
        let (name, theme) = (file.name.clone(), *theme);
        let touch = ladder.touch;
        let opening = chat
            .opening
            .as_ref()
            .is_some_and(|opening| opening.key == key);
        let open = {
            let file = file.clone();
            cx.listener(move |chat, _: &ClickEvent, _, cx| match touch {
                true => chat.preview_gallery(vec![file.clone()], 0, cx),
                false => chat.enlarge(&file, cx),
            })
        };
        let note = opening.then(|| {
            let said = div()
                .px(design::space::SM)
                .py(design::space::XS)
                .bg(theme.surface)
                .text_color(theme.foreground)
                .text_type(ladder.caption)
                .child(words::OPENING);
            div()
                .id(format!("{id}/opening"))
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(said)
        });
        let picture = drawn(picture, (FILE_W.into(), PICTURE_H.into()), name, theme)
            .max_w_full()
            .id(format!("{id}/picture"));
        let button = div()
            .id(id)
            .relative()
            .self_start()
            .max_w_full()
            .role(Role::Button)
            .aria_label(words::open(&file.name))
            .when(opening, |button| button.aria_busy(true))
            .focusable()
            .on_click(open)
            .child(picture)
            .children(note);
        return match holder {
            Some(holder) => {
                crate::copy_picture::opens_its_menu(button, key.clone(), holder, touch, cx)
                    .into_any_element()
            }
            None => button.into_any_element(),
        };
    }
    if let Some(text) = shown.and_then(|shown| shown.text.as_deref()) {
        return crate::ui::snippet::view(chat, id, file, text, cx, theme, ladder);
    }
    let saves = shown.is_some_and(|shown| shown.chunks.is_some());
    let save = {
        let file = file.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| chat.save_file(&file, cx))
    };
    let save = design::icon_button(
        ElementId::Name(format!("{id}/save").into()),
        design::icon("download", ladder.icon),
        words::SAVE,
        ladder,
        theme,
        save,
    )
    .enabled(saves);
    let glyph = match view::file_preview::is_picture(&file.content_type, &file.name) {
        true => "image",
        false => "file",
    };
    let unread = chat.unread_files.get(&key).map(|(_, unread)| *unread);
    let preview = view::file_preview::of_type(
        &file.content_type,
        &file.name,
        chat.shows.unwrap_or_default(),
    );
    let video = chat.host_plays_videos && preview == view::file_preview::Preview::Video;
    let watching = chat
        .watching
        .as_ref()
        .filter(|watching| watching.key == key);
    let playing = chat
        .playing
        .as_ref()
        .is_some_and(|playing| playing.key == key)
        || watching.is_some();
    let refused = (chat.sound_refused.as_ref())
        .filter(|(refused, _)| *refused == key)
        .map(|(_, sentence)| sentence)
        .or_else(|| chat.watch_refused.get(&key))
        .cloned();
    let (said, tone) = match (shown, unread, refused) {
        (Some(_), _, _) if playing => (words::PLAYING.to_owned(), theme.muted),
        (Some(_), _, Some(sentence)) => (sentence, theme.danger),
        (Some(_), _, None) => (words::size(file.size), theme.muted),
        (None, Some(Unread::Absent), _) => (words::FILE_MISSING.to_owned(), theme.danger),
        (None, Some(Unread::Failed | Unread::Refused), _) => {
            (words::FILE_FAILED.to_owned(), theme.danger)
        }
        (None, None | Some(Unread::Reading | Unread::ReadingAgain | Unread::Retrying), _) => {
            (words::FILE_READING.to_owned(), theme.muted)
        }
    };
    let sound = preview == view::file_preview::Preview::Sound;
    let lead = match (video, sound) {
        (true, _) => video_button(&id, file, playing, saves, cx, theme, ladder),
        (false, true) => sound_button(&id, file, playing, saves, cx, theme, ladder),
        (false, false) => design::icon(glyph, ladder.icon)
            .text_color(theme.muted)
            .into_any_element(),
    };
    let poster = (video && watching.is_none() && !chat.watch_refused.contains_key(&key))
        .then(|| chat.unwatched(file))
        .flatten();
    let screen = match (watching, poster.as_ref()) {
        (Some(watching), _) => Some(video_screen(&id, file, watching, true, cx, theme)),
        (None, Some(poster)) => Some(video_screen(&id, file, poster, false, cx, theme)),
        (None, None) => None,
    };
    let named = div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .child(
            div()
                .truncate()
                .text_type(ladder.body)
                .child(file.name.clone()),
        )
        .child(
            div()
                .id(ElementId::Name(format!("{id}/status").into()))
                .text_type(ladder.caption)
                .text_color(tone)
                .child(said),
        );
    let row = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .max_w(FILE_W)
        .p(design::space::SM)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(lead)
        .child(named)
        .child(save);
    match screen {
        Some(screen) => div()
            .id(id)
            .flex()
            .flex_col()
            .max_w(FILE_W)
            .child(screen)
            .child(row)
            .into_any_element(),
        None => row.id(id).into_any_element(),
    }
}

fn video_button(
    id: &str,
    file: &Attachment,
    playing: bool,
    readable: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (glyph, name) = match playing {
        true => ("circle-stop", words::STOP),
        false => ("circle-play", words::PLAY),
    };
    let press = {
        let file = file.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| match playing {
            true => chat.stop_video(cx),
            false => chat.watch_video(&file, cx),
        })
    };
    design::icon_button(
        ElementId::Name(format!("{id}/play").into()),
        design::icon(glyph, ladder.icon),
        name,
        ladder,
        theme,
        press,
    )
    .enabled(readable)
    .into_any_element()
}

fn video_screen(
    id: &str,
    file: &Attachment,
    watching: &Watching,
    watched: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> AnyElement {
    let key = watching.key.clone();
    let piece = match watched {
        true => "video",
        false => "poster",
    };
    let heard = {
        let key = key.clone();
        cx.listener(move |chat: &mut Conversation, state: &MediaState, _, cx| {
            chat.video_state(&key, state, cx)
        })
    };
    let press = {
        let file = file.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| {
            let watched = (chat.watching.as_ref()).is_some_and(|watching| watching.key == key);
            match watched {
                true => chat.pause_or_resume_video(cx),
                false => chat.watch_video(&file, cx),
            }
        })
    };
    let said = match watching.paused {
        true => words::PLAY,
        false => words::PAUSE,
    };
    let video = view::video(
        ElementId::Name(format!("{id}/{piece}").into()),
        watching.file.clone(),
    )
    .paused(watching.paused)
    .on_state(heard)
    .size_full();
    div()
        .id(ElementId::Name(format!("{id}/screen").into()))
        .w(FILE_W)
        .max_w_full()
        .h(PICTURE_H)
        .bg(theme.surface)
        .role(Role::Button)
        .aria_label(said)
        .focusable()
        .on_click(press)
        .child(video)
        .into_any_element()
}

fn sound_button(
    id: &str,
    file: &Attachment,
    playing: bool,
    readable: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (glyph, name) = match playing {
        true => ("circle-stop", words::STOP),
        false => ("circle-play", words::PLAY),
    };
    let press = {
        let file = file.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| match playing {
            true => chat.stop_sound(cx),
            false => chat.play_sound(&file, cx),
        })
    };
    design::icon_button(
        ElementId::Name(format!("{id}/sound").into()),
        design::icon(glyph, ladder.icon),
        name,
        ladder,
        theme,
        press,
    )
    .enabled(readable)
    .into_any_element()
}

pub(crate) fn over(
    chat: &Conversation,
    screen: AnyElement,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let dismiss = cx.listener(|chat, _: &(), _window, cx| {
        chat.enlarged = None;
        cx.notify();
    });
    let (label, whole) = match chat.enlarged.as_ref() {
        Some(Enlarged::Gallery(gallery)) => (
            gallery.file().name.clone(),
            Some(self::gallery::whole(chat, gallery, cx, theme, ladder)),
        ),
        Some(Enlarged::File(file)) => (file.name.clone(), whole(chat, file, cx, theme, ladder)),
        Some(Enlarged::Face { account, name }) => (name.clone(), face(chat, *account, name, cx)),
        None => (String::new(), None),
    };
    modal_overlay(WHOLE_OVERLAY, label, screen, whole)
        .fit_base(chat.fits_frame())
        .flex()
        .items_center()
        .justify_center()
        .p(INSET)
        .backdrop(hsla(0., 0., 0., 0.55))
        .on_dismiss(dismiss)
        .into_any_element()
}

fn face(
    chat: &Conversation,
    account: u64,
    name: &str,
    cx: &mut Context<Conversation>,
) -> Option<AnyElement> {
    let image = chat.faces.of(account, cx)?;
    let size = view::picture::picture_size(image.bytes())?;
    let inset = 2. * f32::from(INSET);
    let (width, height) = chat.layout.viewport;
    let picture = fitted(img(image), size, (width - inset, height - inset))
        .id(format!("{WHOLE}/image"))
        .role(Role::Image)
        .aria_label(name.to_owned());
    let whole = div()
        .id(WHOLE)
        .flex()
        .flex_col()
        .items_center()
        .child(picture);
    Some(whole.into_any_element())
}

fn whole(
    chat: &Conversation,
    file: &Attachment,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let shown = chat.shown_files.get(&(file.path.clone(), file.snapshot))?;
    let picture = shown.picture.as_ref()?;
    let inset = 2. * f32::from(INSET);
    let (width, height) = chat.layout.viewport;
    let room = (width - inset, height - inset);
    let save = {
        let file = file.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| chat.save_file(&file, cx))
    };
    let open = {
        let path = file.path.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_in_files(&path, cx))
    };
    let save = button(format!("{WHOLE}/save"), words::SAVE, ladder, theme, save)
        .enabled(shown.chunks.is_some());
    let open = button(
        format!("{WHOLE}/open"),
        words::OPEN_IN_FILES,
        ladder,
        theme,
        open,
    );
    let picture = drawn(picture, room, file.name.clone(), *theme)
        .flex_shrink(1.)
        .min_h(px(0.))
        .id(format!("{WHOLE}/image"))
        .role(Role::Image)
        .aria_label(file.name.clone());
    let buttons = div()
        .flex()
        .flex_none()
        .gap(design::space::SM)
        .child(save)
        .child(open);
    let whole = div()
        .id(WHOLE)
        .max_h(px(room.1))
        .flex()
        .flex_col()
        .items_center()
        .gap(design::space::SM)
        .child(picture)
        .child(buttons);
    Some(whole.into_any_element())
}
