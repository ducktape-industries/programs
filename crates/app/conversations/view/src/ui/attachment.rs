//! A file a message carries, as both designs draw it: the picture itself, or a video's first picture
//! where the host plays it (a tap plays it in place, `Conversation::see`), a voice's card, else a
//! row with its name, Download (`file.save`) and its size once read. What a voice says stands under it.
mod film;
mod gallery;
pub(crate) mod line;

use conversations_contract::message::Attachment;
use gallery_view::{Around, InPlace, PicturePlace, opens_in_place};
use view::Rems;
use view::design::{Ladder, PlayAct, play_line};
use view::prelude::*;
use view::{Div, Img, Stateful};

use super::{button, full};
use crate::attach::gallery::seen;
use crate::attach::{DrawnFrom, Enlarged, Place, Unread, Watching};
use crate::composer::attachments::is_on_its_way;
use crate::pressed_on::{Holder, PressedOn};
use crate::{Conversation, Pane, words};

pub(crate) const FILE_W: Pixels = px(360.);
pub(crate) const PICTURE_H: Pixels = px(240.);
const WHOLE: &str = "chat-picture";
pub(crate) const WHOLE_OVERLAY: &str = "chat-picture-overlay";

fn drawn(
    from: DrawnFrom,
    size: (f32, f32),
    fit: fn() -> ObjectFit,
    name: String,
    theme: Theme,
) -> Img {
    let drawn = match from {
        DrawnFrom::Photo(photo) => img(photo),
        DrawnFrom::File(blobs, photo) => blob_img(blobs)
            .with_loading(move || match &photo {
                Some(photo) => {
                    let photo = img(photo.clone()).size_full().object_fit(fit());
                    photo.into_any_element()
                }
                None => div().size_full().bg(theme.surface).into_any_element(),
            })
            .with_fallback(move || not_drawn(&name, &theme).size_full().into_any_element()),
    };
    in_its_shape(drawn, size).object_fit(fit())
}

/// As large as `size`, but no wider than the pane, in its own shape. Each box around a picture is laid
/// out so too, since one that asks the picture for its height hears the height at its full width. A
/// column asks as well, and would end blank under a picture that a narrow pane made smaller, so in one
/// it stands in a block, which is as tall as the picture has become.
fn in_its_shape<E: Styled>(drawn: E, (wide, high): (f32, f32)) -> E {
    drawn
        .w(px(wide))
        .max_w_full()
        .aspect_ratio(wide / high)
        .flex_none()
}

/// The place of a picture until its sides are known, as large as one is drawn here at most, which most
/// are: what stands around it is then moved little, or not at all, once they are.
fn coming(id: String, name: &str, theme: &Theme) -> Stateful<Div> {
    in_its_shape(div().id(id).flex(), (FILE_W.into(), PICTURE_H.into()))
        .items_center()
        .justify_center()
        .bg(theme.surface)
        .role(Role::Button)
        .aria_label(words::open(name))
        .aria_busy(true)
        .child(design::reading("opening", words::OPENING, theme))
}

fn not_drawn(name: &str, theme: &Theme) -> Div {
    design::quiet(words::not_drawn(name), theme)
        .p(design::space::SM)
        .overflow_hidden()
}

/// What stands over a file while the device's viewer waits for the whole of it.
fn opening(id: &str, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let said = div()
        .id("said")
        .px(design::space::SM)
        .py(design::space::XS)
        .bg(theme.surface)
        .text_color(theme.foreground)
        .text_type(ladder.secondary)
        .child(words::OPENING);
    div()
        .id(format!("{id}/opening"))
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(design::spinner_after(said, theme))
}

fn standing(
    id: String,
    place: InPlace,
    drawn: impl IntoElement,
    size: (f32, f32),
    theme: &Theme,
) -> Stateful<Div> {
    let stands = in_its_shape(div().id(id).flex(), size);
    match place {
        InPlace::Gone => stands.bg(theme.surface),
        InPlace::Beside => stands.child(drawn),
        InPlace::Named(name) => stands.motion(opens_in_place(name)).child(drawn),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn view(
    chat: &Conversation,
    id: String,
    file: &Attachment,
    holder: Option<Holder>,
    pane: Option<Pane>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let words = crate::spoken::under(chat, &id, file, holder, cx, theme, ladder);
    let file = itself(chat, id, file, holder, pane, cx, theme, ladder);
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
    pane: Option<Pane>,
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
        let is_opening = chat.is_opening(file);
        let open = {
            let (from, file) = ((id.clone(), holder), file.clone());
            cx.listener(move |chat, _: &ClickEvent, _, cx| {
                chat.see(from.clone(), vec![file.clone()], 0, None, touch, cx)
            })
        };
        let note = is_opening.then(|| opening(&id, &theme, ladder));
        let size = view::picture::fit(drawing.size, (FILE_W.into(), PICTURE_H.into()));
        let drawn = drawn(drawing.from, size, || ObjectFit::Contain, name, theme);
        let (film, played) = (format!("{id}/film"), files.picture_played(&key));
        let told = {
            let key = key.clone();
            cx.listener(move |chat: &mut Conversation, state: &MediaState, _, cx| {
                (chat.files_held()).update(cx, |files, cx| files.picture_told(&key, state, cx))
            })
        };
        let does = {
            let key = key.clone();
            cx.listener(move |chat: &mut Conversation, act: &PlayAct, _, cx| {
                (chat.files_held())
                    .update(cx, |files, cx| files.play_picture(&key, act.clone(), cx))
            })
        };
        let place = PicturePlace {
            files: &id,
            which: 0,
        };
        let place = place.holds(chat.picture_up().map(|up| up.place()));
        let line = match place {
            InPlace::Gone => None,
            InPlace::Beside | InPlace::Named(_) => {
                play_line(format!("{id}/play"), film.clone(), &played, does)
            }
        };
        let line = line.and_then(|line| line.under(size.0, ladder, &theme, cx));
        let drawn = played.of_a_picture(film, drawn, told);
        let picture = standing(format!("{id}/picture"), place, drawn, size, &theme);
        let button = div()
            .id(id)
            .relative()
            .self_start()
            .max_w_full()
            .role(Role::Button)
            .aria_label(words::open(&file.name))
            .when(is_opening || !is_up, |button| button.aria_busy(true))
            .focusable()
            .when(is_up, |button| button.on_click(open).consumes_click())
            .child(picture)
            .children(note);
        let button = design::focus_shown(button, &theme, |button| button);
        let button = match holder.filter(|_| chat.opens_over()) {
            Some(holder) => {
                let on = PressedOn::Picture(key.clone());
                crate::pressed_on::opens_its_menu(button, on, holder, touch, cx).into_any_element()
            }
            None => button.into_any_element(),
        };
        let holds = in_its_shape(div().relative().flex(), size);
        let room = match view::file_preview::may_move(&file.content_type, &file.name) {
            true => design::play_room(size.0, ladder, cx),
            false => Rems::ZERO,
        };
        return div()
            .w_full()
            .mb(room)
            .child(holds.child(button).children(line))
            .into_any_element();
    }
    let unread = files.unread(file);
    let is_coming = unread == Some(Unread::Reading);
    let preview = view::file_preview::of_type(
        &file.content_type,
        &file.name,
        files.shows.unwrap_or_default(),
    );
    if is_coming && preview == view::file_preview::Preview::Picture {
        return coming(id, &file.name, theme).into_any_element();
    }
    if let Some(text) = shown.and_then(|shown| shown.text.as_deref()) {
        let pane = holder.map(|(pane, _)| pane);
        return crate::ui::snippet::view(chat, pane, id, file, text, cx, theme, ladder);
    }
    let saves = shown.is_some_and(|shown| shown.chunks.is_some());
    let glyph = match view::file_preview::is_picture(&file.content_type, &file.name) {
        true => "image",
        false => "file",
    };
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
    let video = files.plays_video(file);
    let started = files.started_here(&key, &id);
    let watching = match pane {
        Some(_) => started.filter(|watching| watching.at == Place::Card),
        None => files.watching_at(&key, Place::Gallery),
    };
    let watched = watching.map(|watching| !watching.played.stands());
    let playing = files.listened(file).is_some() || watched == Some(true);
    let refused = (files.sound_refused(file).map(str::to_owned)).or_else(|| {
        files
            .watch_refused
            .get(&key)
            .and_then(|refused| refused.why())
    });
    let (said, tone, waits) = match (shown, unread, refused) {
        (_, Some(Unread::Failed), _) => (words::FILE_FAILED.to_owned(), theme.danger, false),
        (Some(_), _, _) if playing => (words::PLAYING.to_owned(), theme.muted, false),
        (Some(_), _, Some(sentence)) => (sentence, theme.danger, false),
        (Some(_), _, None) => (words::size(file.size), theme.muted, false),
        (None, Some(Unread::Absent), _) => (words::FILE_MISSING.to_owned(), theme.danger, false),
        (None, None, _) if is_on_its_way(file) => (words::size(file.size), theme.muted, false),
        (None, None | Some(Unread::Reading), _) => (words::size(file.size), theme.muted, true),
    };
    let sound = chat.host_plays_voices && preview == view::file_preview::Preview::Sound;
    let lead = match (video, sound) {
        (true, _) => video_button(
            &id,
            file,
            pane,
            watched,
            saves,
            files.watch_refused.contains_key(&key),
            cx,
            theme,
            ladder,
        ),
        (false, true) => sound_button(&id, file, playing, saves, cx, theme, ladder),
        (false, false) => design::icon(glyph, ladder.icon)
            .text_color(theme.muted)
            .into_any_element(),
    };
    let screen = match watching {
        Some(watching) => Some(film::player(watching, cx)),
        None if started.is_some() => None,
        None => files
            .poster(file)
            .map(|poster| film::poster(&id, file, poster, cx)),
    };
    let screen = match screen {
        Some(video) => Some(video_screen(
            chat,
            (&id, holder, pane),
            file,
            video,
            watching,
            cx,
            theme,
            ladder,
        )),
        None if started.is_some() || (video && is_coming) => Some(
            div()
                .w(FILE_W)
                .max_w_full()
                .h(PICTURE_H)
                .bg(theme.surface)
                .into_any_element(),
        ),
        None => None,
    };
    let narrow = chat.layout.narrow();
    let named = match (shown, pane) {
        (Some(_), Some(_)) => opens(chat, &id, file, &said, cx, theme),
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
                .text_type(ladder.secondary)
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
    let line = watching
        .and_then(|watching| film::line_under(&id, watching, FILE_W.into(), cx, theme, ladder));
    let over_the_screen = || div().absolute().top_0().left_0().w_full().h(PICTURE_H);
    let line = line.map(|line| over_the_screen().child(line));
    let note = chat.is_opening(file).then(|| opening(&id, theme, ladder));
    match screen {
        Some(screen) => div()
            .id(id)
            .relative()
            .flex()
            .flex_col()
            .max_w(FILE_W)
            .child(screen)
            .child(row)
            .children(line)
            .children(note.map(|note| over_the_screen().child(note)))
            .into_any_element(),
        None => row.id(id).relative().children(note).into_any_element(),
    }
}

/// The link to a file in Files, once the network's files hold it.
fn link_to(chat: &Conversation, file: &Attachment) -> Option<String> {
    let link = crate::links::file_link(&chat.session.chain_id, file);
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
    pane: Option<Pane>,
    watched: Option<bool>,
    readable: bool,
    refused: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (glyph, does) = match watched {
        Some(true) => ("circle-stop", words::STOP),
        Some(false) | None => ("circle-play", words::PLAY),
    };
    let hand_on = ladder.touch && refused;
    let name = match hand_on {
        true => words::open(&file.name),
        false => words::does_to(&does, &file.name),
    };
    let press = {
        let file = file.clone();
        let id = id.to_owned();
        cx.listener(move |chat, _: &ClickEvent, _, cx| {
            if hand_on {
                return chat.preview_gallery(vec![file.clone()], 0, cx);
            }
            chat.files_held().update(cx, |files, cx| match watched {
                Some(true) => files.stop_video(cx),
                _ => files.press_video(&file, pane.map(|pane| (pane, id.as_str())), cx),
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

#[allow(clippy::too_many_arguments)]
fn video_screen(
    chat: &Conversation,
    (id, holder, pane): (&str, Option<Holder>, Option<Pane>),
    file: &Attachment,
    video: view::Video,
    watching: Option<&Watching>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let opens = !ladder.touch && watching.is_none();
    let press = {
        let (from, file) = ((id.to_owned(), holder), file.clone());
        cx.listener(move |chat, _: &ClickEvent, _, cx| {
            if opens {
                return chat.see(from.clone(), vec![file.clone()], 0, None, false, cx);
            }
            chat.files_held().update(cx, |files, cx| {
                files.press_video(&file, pane.map(|pane| (pane, from.0.as_str())), cx)
            })
        })
    };
    let said = match opens {
        true => words::open(&file.name),
        false => film::label(file, watching),
    };
    let stands = watching.is_none_or(|watching| watching.played.stands());
    let enlarge = watching.filter(|_| chat.opens_over()).map(|_| {
        let (from, file) = (id.to_owned(), file.clone());
        let press = cx.listener(move |chat, _: &ClickEvent, _, cx| {
            chat.enlarge_video(from.clone(), vec![file.clone()], 0, None, cx)
        });
        film::enlarge(id, theme, ladder, press)
    });
    let screen = div()
        .id(format!("{id}/screen"))
        .relative()
        .size_full()
        .bg(theme.surface)
        .role(Role::Button)
        .aria_label(said)
        .focusable()
        .on_click(press)
        .consumes_click()
        .child(video)
        .when(stands, |screen| {
            screen.child(gallery::played(ladder, theme))
        });
    div()
        .relative()
        .w(FILE_W)
        .max_w_full()
        .h(PICTURE_H)
        .child(design::focus_shown(screen, theme, |screen| screen))
        .children(enlarge)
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
    let (label, around, whole) = match chat.enlarged.as_ref() {
        Some(Enlarged::Gallery(gallery)) => {
            let gallery = gallery.get();
            let wide = gallery::wide_film(chat, &gallery, cx, ladder);
            let around = Around::a_gallery(wide.is_some() || gallery.reads_colours());
            let whole = wide
                .unwrap_or_else(|| gallery_view::whole(chat, &gallery, cx, theme, ladder))
                .children(crate::heard::told_of_the_files(chat, cx));
            let name = seen(&gallery).name.clone();
            (name, around, Some(whole.into_any_element()))
        }
        Some(Enlarged::Face {
            account,
            name,
            room,
        }) => {
            let around = Around::plain();
            let whole = face(chat, *account, name, *room, around.backdrop(), cx);
            (name.clone(), around, whole)
        }
        None => (String::new(), Around::dim(), None),
    };
    gallery_view::over(WHOLE_OVERLAY, (label, around), screen, whole)
        .fit_base(chat.fits_frame())
        .on_dismiss(cx.listener(dismiss))
        .into_any_element()
}

fn dismiss<E>(chat: &mut Conversation, _: &E, _: &mut Window, cx: &mut Context<Conversation>) {
    chat.enlarge(None);
    cx.notify();
}

fn face(
    chat: &Conversation,
    account: u64,
    name: &str,
    room: Option<Size<Pixels>>,
    backdrop: Hsla,
    cx: &mut Context<Conversation>,
) -> Option<AnyElement> {
    let image = chat.faces().of(account).picture.drawn()?;
    let size = view::picture::picture_size(image.bytes())?;
    let bounds = cx.listener(|chat, bounds: &Bounds<Pixels>, _, cx| {
        if let Some(Enlarged::Face { room, .. }) = &mut chat.enlarged {
            *room = Some(bounds.size);
            cx.notify();
        }
    });
    let outside = div()
        .id("chat-picture/outside")
        .absolute()
        .inset_0()
        .role(Role::Button)
        .aria_label(say!(close))
        .focusable()
        .on_click(cx.listener(dismiss));
    let whole = room.map(|room| {
        let space = (room.width.into(), room.height.into());
        let (width, height) = view::picture::fit(size, space);
        let picture = img(image)
            .id(format!("{WHOLE}/image"))
            .size_full()
            .object_fit(ObjectFit::Contain)
            .role(Role::Image)
            .aria_label(name.to_owned());
        div()
            .id(WHOLE)
            .w(px(width))
            .h(px(height))
            .flex_none()
            .occlude()
            .bg(cx.global::<Theme>().surface)
            .child(picture)
    });
    let inside = div()
        .relative()
        .size_full()
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .child(outside)
        .children(whole);
    let room = sensor("chat-picture/room", inside)
        .size_full()
        .on_bounds(bounds);
    let stage = div()
        .id("chat-picture/stage")
        .size_full()
        .full_bleed(view::wire::FullBleed { dark: true })
        .bg(backdrop)
        .child(room);
    Some(stage.into_any_element())
}
