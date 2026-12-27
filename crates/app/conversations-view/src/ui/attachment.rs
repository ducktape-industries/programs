//! A file a message carries, as both designs draw it: the picture itself, or a video's first picture
//! where the host plays it (a press opens either whole, `Conversation::see`), a voice's card, else a
//! row with its name, Download (`file.save`) and its size once read. What a voice says stands under it.
mod gallery;
mod ground;
pub(crate) mod line;

use conversations_contract::message::Attachment;
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Img, Stateful};

use super::{button, full};
use crate::attach::gallery::{InPlace, PicturePlace, opens_in_place};
use crate::attach::{Drawing, Enlarged, Place, Unread, Watching};
use crate::composer::attachments::is_on_its_way;
use crate::copy_picture::Holder;
use crate::{Conversation, words};

pub(crate) const FILE_W: Pixels = px(360.);
pub(crate) const PICTURE_H: Pixels = px(240.);
const INSET: Pixels = px(24.);
const WHOLE: &str = "chat-picture";
pub(crate) const WHOLE_OVERLAY: &str = "chat-picture-overlay";

/// The layers a picture is drawn in: the photo this device sent, and over it the blobs of its file,
/// which wait behind a plate only where no photo stands under them.
fn drawn(
    drawing: Drawing,
    (wide, high): (f32, f32),
    fit: fn() -> ObjectFit,
    name: String,
    theme: Theme,
) -> Vec<Img> {
    let layer =
        |image: Img| (image.w(px(wide)).h(px(high)).flex_none().max_w_full()).object_fit(fit());
    let is_covered = drawing.blobs.is_some();
    let photo = (drawing.photo).map(|photo| match is_covered {
        true => layer(img(photo)).absolute().top_0().left_0(),
        false => layer(img(photo)),
    });
    let has_a_photo = photo.is_some();
    let kept = drawing.blobs.map(|blobs| {
        let kept = layer(blob_img(blobs))
            .with_fallback(move || not_drawn(&name, &theme).size_full().into_any_element());
        match has_a_photo {
            true => kept,
            false => {
                kept.with_loading(move || div().size_full().bg(theme.surface).into_any_element())
            }
        }
    });
    photo.into_iter().chain(kept).collect()
}

fn not_drawn(name: &str, theme: &Theme) -> Div {
    design::quiet(words::not_drawn(name), theme)
        .p(design::space::SM)
        .overflow_hidden()
}

fn bounded(image: Img, (width, height): (u32, u32)) -> Img {
    image
        .w(px(width as f32))
        .h(px(height as f32))
        .min_w(px(0.))
        .min_h(px(0.))
        .max_w_full()
        .max_h_full()
        .object_fit(ObjectFit::Contain)
}

fn standing(
    chat: &Conversation,
    id: String,
    place: PicturePlace<'_>,
    drawn: Vec<Img>,
    (wide, high): (f32, f32),
    theme: &Theme,
) -> Stateful<Div> {
    let seen = chat.picture_up().map(|up| up.place());
    let stands = div().id(id).flex().flex_none().max_w_full();
    match place.holds(seen) {
        InPlace::Gone => stands.w(px(wide)).h(px(high)).bg(theme.surface),
        InPlace::Beside => stands.children(drawn),
        InPlace::Named(name) => stands.motion(opens_in_place(name)).children(drawn),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn view(
    chat: &Conversation,
    id: String,
    file: &Attachment,
    holder: Option<Holder>,
    at: Place,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let words = crate::spoken::under(chat, &id, file, holder, cx, theme, ladder);
    let file = itself(chat, id, file, holder, at, cx, theme, ladder);
    let Some(words) = words else {
        return file;
    };
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(file)
        .child(words)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn itself(
    chat: &Conversation,
    id: String,
    file: &Attachment,
    holder: Option<Holder>,
    at: Place,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if let Some(carried) = chat.carried_voice(file) {
        return super::voice::card(chat, id, file, carried, cx, theme, ladder);
    }
    let key = (file.path.clone(), file.snapshot);
    let files = chat.files();
    let shown = files.shown(file);
    if let Some(drawing) = chat.drawing(file) {
        let (name, theme) = (file.name.clone(), *theme);
        let touch = ladder.touch;
        let is_up = !is_on_its_way(file);
        let opening = chat
            .opening
            .as_ref()
            .is_some_and(|opening| opening.key == key);
        let open = {
            let (from, file) = ((id.clone(), holder), file.clone());
            cx.listener(move |chat, _: &ClickEvent, _, cx| {
                chat.see(from.clone(), vec![file.clone()], 0, None, touch, cx)
            })
        };
        let note = opening.then(|| {
            let said = div()
                .id("said")
                .px(design::space::SM)
                .py(design::space::XS)
                .bg(theme.surface)
                .text_color(theme.foreground)
                .text_type(ladder.caption)
                .child(words::OPENING);
            let said = design::spinner_after(said, &theme);
            div()
                .id(format!("{id}/opening"))
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(said)
        });
        let size = view::picture::fit(drawing.size, (FILE_W.into(), PICTURE_H.into()));
        let drawn = drawn(drawing, size, || ObjectFit::Contain, name, theme);
        let picture = standing(
            chat,
            format!("{id}/picture"),
            PicturePlace {
                files: &id,
                which: 0,
            },
            drawn,
            size,
            &theme,
        );
        let button = div()
            .id(id)
            .relative()
            .self_start()
            .max_w_full()
            .role(Role::Button)
            .aria_label(words::open(&file.name))
            .when(opening || !is_up, |button| button.aria_busy(true))
            .focusable()
            .when(is_up, |button| button.on_click(open).consumes_click())
            .child(picture)
            .children(note);
        let button = design::focus_shown(button, &theme, |button| button);
        return match holder.filter(|_| chat.opens_over()) {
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
    let glyph = match view::file_preview::is_picture(&file.content_type, &file.name) {
        true => "image",
        false => "file",
    };
    let unread = files.unread(file);
    let act = match unread {
        Some(Unread::Failed) => {
            let again = cx.listener(|chat, _: &ClickEvent, _, cx| {
                (chat.files_held()).update(cx, |files, cx| files.retry(cx));
            });
            let again = button(
                format!("{id}/again"),
                words::TRY_AGAIN,
                ladder,
                theme,
                again,
            );
            again.small().into_any_element()
        }
        Some(Unread::Absent | Unread::Reading) | None => {
            let name = words::does_to(&words::DOWNLOAD, &file.name);
            let save = save(chat, &id, file, name, cx, theme, ladder);
            save.enabled(saves).into_any_element()
        }
    };
    let preview = view::file_preview::of_type(
        &file.content_type,
        &file.name,
        files.shows.unwrap_or_default(),
    );
    let video = files.plays_video(file);
    let watching = files.watching_at(&key, at);
    let playing = files.listened(file).is_some() || watching.is_some();
    let refused = (files.sound_refused(file).map(str::to_owned))
        .or_else(|| files.watch_refused.get(&key).cloned());
    let (said, tone, waits) = match (shown, unread, refused) {
        (_, Some(Unread::Failed), _) => (words::FILE_FAILED.to_owned(), theme.danger, false),
        (Some(_), _, _) if playing => (words::PLAYING.to_owned(), theme.muted, true),
        (Some(_), _, Some(sentence)) => (sentence, theme.danger, false),
        (Some(_), _, None) => (words::size(file.size), theme.muted, false),
        (None, Some(Unread::Absent), _) => (words::FILE_MISSING.to_owned(), theme.danger, false),
        (None, None, _) if is_on_its_way(file) => (words::size(file.size), theme.muted, false),
        (None, None | Some(Unread::Reading), _) => {
            (words::FILE_READING.to_owned(), theme.muted, true)
        }
    };
    let sound = chat.host_plays_voices && preview == view::file_preview::Preview::Sound;
    let lead = match (video, sound) {
        (true, _) => video_button(&id, file, at, playing, saves, cx, theme, ladder),
        (false, true) => sound_button(&id, file, playing, saves, cx, theme, ladder),
        (false, false) => design::icon(glyph, ladder.icon)
            .text_color(theme.muted)
            .into_any_element(),
    };
    let poster = match watching {
        Some(_) => None,
        None => files.poster(file, at),
    };
    let touch = ladder.touch;
    let screen = match (watching, poster.as_ref()) {
        (Some(watching), _) => Some(video_screen(
            (&id, holder),
            file,
            watching,
            true,
            touch,
            cx,
            theme,
        )),
        (None, Some(poster)) => Some(video_screen(
            (&id, holder),
            file,
            poster,
            false,
            touch,
            cx,
            theme,
        )),
        (None, None) => None,
    };
    let narrow = chat.layout.narrow();
    let named = match (shown, at) {
        (Some(_), Place::Card) => opens(chat, &id, file, &said, cx, theme),
        _ => div().id(ElementId::Name(format!("{id}/named").into())),
    };
    let named = named
        .min_w(px(0.))
        .flex()
        .flex_col()
        .child(
            div()
                .when(!narrow, |name| name.truncate())
                .text_type(ladder.body)
                .child(file.name.clone()),
        )
        .child({
            let line = div()
                .id(ElementId::Name(format!("{id}/status").into()))
                .text_type(ladder.caption)
                .text_color(tone)
                .child(said);
            match waits {
                true => design::spinner_after(line, theme),
                false => line,
            }
        });
    let row = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .max_w(FILE_W)
        .p(design::space::SM)
        .border_1()
        .border_color(theme.border)
        .bg(full::in_a_line(chat, theme));
    let row = match narrow {
        true => (row.flex_wrap())
            .child(named.w_full().flex_none())
            .child(lead)
            .child(div().flex_1())
            .child(act),
        false => row.child(lead).child(named.flex_1()).child(act),
    };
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

/// The link to a file in Files, once the network's files hold it.
fn link_to(chat: &Conversation, file: &Attachment) -> Option<String> {
    let link = crate::links::file_link(&chat.session.chain_id, &file.path);
    link.filter(|_| !is_on_its_way(file))
}

/// The block of a file's name and the line under it, which opens the file beside the room once the
/// network's files hold it.
pub(crate) fn opens(
    chat: &Conversation,
    id: &str,
    file: &Attachment,
    said: &str,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Stateful<Div> {
    let named = div().id(ElementId::Name(format!("{id}/named").into()));
    let Some(link) = link_to(chat, file) else {
        return named;
    };
    let address = link.clone();
    let open = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_in_pane(link.clone(), cx));
    let raised = theme.surface_raised;
    let named = named
        .resource(address)
        .role(Role::Link)
        .aria_label(format!("{}, {said}", words::open(&file.name)))
        .focusable()
        .hover(move |style| style.bg(raised))
        .on_click(open)
        .consumes_click()
        .consumes_keys(["enter", "space"]);
    design::focus_shown(named, theme, |named| named)
}

pub(crate) fn save(
    chat: &Conversation,
    id: &str,
    file: &Attachment,
    name: String,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> design::IconButton<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<>> {
    let control = format!("{id}/save");
    let saved = chat.answers.of(&control, cx);
    let glyph = design::done_icon(
        "download",
        words::downloaded(&file.name),
        saved,
        ladder.icon,
        theme,
    );
    let (kept, answers) = (file.clone(), control.clone());
    let press = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        chat.save_file(&kept, answers.clone(), cx);
    });
    design::icon_button(
        ElementId::Name(control.into()),
        glyph,
        name,
        ladder,
        theme,
        press,
    )
    .busy(chat.is_downloading(file))
}

#[allow(clippy::too_many_arguments)]
fn video_button(
    id: &str,
    file: &Attachment,
    at: Place,
    playing: bool,
    readable: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (glyph, does) = match playing {
        true => ("circle-stop", words::STOP),
        false => ("circle-play", words::PLAY),
    };
    let name = words::does_to(&does, &file.name);
    let press = {
        let file = file.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| {
            chat.files_held().update(cx, |files, cx| match playing {
                true => files.stop_video(cx),
                false => files.watch_video(&file, at, cx),
            })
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
    (id, holder): (&str, Option<Holder>),
    file: &Attachment,
    watching: &Watching,
    watched: bool,
    touch: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> AnyElement {
    let (key, at) = (watching.key.clone(), watching.at);
    let piece = match watched {
        true => "video",
        false => "poster",
    };
    let heard = {
        let key = key.clone();
        cx.listener(move |chat: &mut Conversation, state: &MediaState, _, cx| {
            chat.files_held()
                .update(cx, |files, cx| files.video_state(&key, at, state, cx))
        })
    };
    let press = {
        let (from, file) = ((id.to_owned(), holder), file.clone());
        cx.listener(move |chat, _: &ClickEvent, _, cx| {
            let watched = chat.files().watching_at(&key, at).is_some();
            match (watched, at) {
                (true, _) => chat
                    .files_held()
                    .update(cx, |files, cx| files.pause_or_resume_video(cx)),
                (false, Place::Card) => {
                    chat.see(from.clone(), vec![file.clone()], 0, None, touch, cx)
                }
                (false, Place::Gallery) => chat
                    .files_held()
                    .update(cx, |files, cx| files.watch_video(&file, at, cx)),
            }
        })
    };
    let said = match (watched, at, watching.paused) {
        (false, Place::Card, _) => words::open(&file.name),
        (_, _, true) => words::does_to(&words::PLAY, &file.name),
        (_, _, false) => words::does_to(&words::PAUSE, &file.name),
    };
    let video = view::video(
        ElementId::Name(format!("{id}/{piece}").into()),
        watching.file.clone(),
    )
    .paused(watching.paused)
    .on_state(heard)
    .size_full();
    let screen = div()
        .id(ElementId::Name(format!("{id}/screen").into()))
        .w(FILE_W)
        .max_w_full()
        .h(PICTURE_H)
        .bg(theme.surface)
        .role(Role::Button)
        .aria_label(said)
        .focusable()
        .on_click(press)
        .consumes_click()
        .child(video);
    design::focus_shown(screen, theme, |screen| screen).into_any_element()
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
    let (glyph, does) = match playing {
        true => ("circle-stop", words::STOP),
        false => ("circle-play", words::PLAY),
    };
    let name = words::does_to(&does, &file.name);
    let press = {
        let file = file.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| {
            chat.files_held().update(cx, |files, cx| match playing {
                true => files.stop_sound(cx),
                false => files.listen(&file, cx),
            })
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
        chat.enlarge(None);
        cx.notify();
    });
    let around = (INSET, hsla(0., 0., 0., 0.55));
    let (label, (inset, backdrop), whole) = match chat.enlarged.as_ref() {
        Some(Enlarged::Gallery(gallery)) => {
            let gallery = gallery.get();
            let around = match chat.files().host_shrinks_pictures {
                true => (px(0.), Hsla::transparent_black()),
                false => around,
            };
            let whole = self::gallery::whole(chat, &gallery, cx, theme, ladder);
            (gallery.file().name.clone(), around, Some(whole))
        }
        Some(Enlarged::Face { account, name }) => {
            (name.clone(), around, face(chat, *account, name))
        }
        None => (String::new(), around, None),
    };
    modal_overlay(WHOLE_OVERLAY, label, screen, whole)
        .fit_base(chat.fits_frame())
        .flex()
        .items_center()
        .justify_center()
        .p(inset)
        .backdrop(backdrop)
        .on_dismiss(dismiss)
        .into_any_element()
}

fn face(chat: &Conversation, account: u64, name: &str) -> Option<AnyElement> {
    let image = chat.faces().of(account).picture.drawn()?;
    let size = view::picture::picture_size(image.bytes())?;
    let picture = bounded(img(image), size)
        .id(format!("{WHOLE}/image"))
        .role(Role::Image)
        .aria_label(name.to_owned());
    let whole = div()
        .id(WHOLE)
        .min_w(px(0.))
        .min_h(px(0.))
        .max_w_full()
        .max_h_full()
        .flex()
        .flex_col()
        .child(picture);
    Some(whole.into_any_element())
}
