//! Shared message thumbnails and the gallery overlay: pictures fitted and zoomed, videos played.
use crate::attach::gallery::{Action, Direction, Draw, Gallery, Step};
use crate::attach::{Place, Tile};
use crate::copy_picture::Holder;
use crate::{Conversation, words};
use conversations_contract::message::Attachment;
use view::design::Ladder;
use view::prelude::*;
use view::wire::interactivity::TouchPhase;

const THUMBNAIL_HEIGHT: Pixels = px(180.);

pub(crate) fn thumbnail() -> (f32, f32) {
    (f32::from(super::FILE_W) / 2., f32::from(THUMBNAIL_HEIGHT))
}

pub(crate) fn view(
    chat: &Conversation,
    id: String,
    files: &[&Attachment],
    holder: Option<Holder>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let theme = *theme;
    let all: Vec<_> = files.iter().map(|file| (*file).clone()).collect();
    let touch = ladder.touch;
    let ready = chat.gallery_ready(&all);
    let rows = files
        .chunks(2)
        .enumerate()
        .map(|(row, files)| {
            let cells = files
                .iter()
                .enumerate()
                .map(|(column, file)| {
                    let selected = row * 2 + column;
                    let key = format!("{id}/{selected}");
                    let named = |status: String| {
                        div()
                            .flex()
                            .flex_col()
                            .child(file.name.clone())
                            .child(status)
                            .into_any_element()
                    };
                    let content = match chat.tile(file) {
                        Tile::Picture(picture) => {
                            super::drawn(picture, thumbnail(), file.name.clone(), theme)
                                .max_w_full()
                                .id(format!("{key}/picture"))
                                .into_any_element()
                        }
                        Tile::Video(poster) => {
                            let file_key = (file.path.clone(), file.snapshot);
                            let heard = cx.listener(
                                move |chat: &mut Conversation, state: &MediaState, _, cx| {
                                    chat.video_state(&file_key, Place::Card, state, cx)
                                },
                            );
                            let still = view::video(
                                ElementId::Name(format!("{key}/poster").into()),
                                poster,
                            )
                            .paused(true)
                            .on_state(heard)
                            .size_full();
                            div()
                                .relative()
                                .size_full()
                                .child(still)
                                .child(played(ladder, &theme))
                                .into_any_element()
                        }
                        Tile::Opening => div()
                            .flex()
                            .flex_col()
                            .child(file.name.clone())
                            .child(design::spinner_after(
                                div().id("opening").child(words::OPENING),
                                words::OPENING,
                                &theme,
                            ))
                            .into_any_element(),
                        Tile::Missing => named(words::FILE_MISSING.to_owned()),
                        Tile::Failed => named(words::FILE_FAILED.to_owned()),
                        Tile::NoPicture => named(words::size(file.size)),
                    };
                    let files = all.clone();
                    let open = cx.listener(move |chat, _: &ClickEvent, _, cx| match touch {
                        true => chat.preview_gallery(files.clone(), selected, cx),
                        false => chat.open_gallery(files.clone(), selected, cx),
                    });
                    let picture_key = (file.path.clone(), file.snapshot);
                    let tile = div()
                        .id(key)
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .h(THUMBNAIL_HEIGHT)
                        .bg(theme.surface)
                        .overflow_hidden()
                        .role(Role::Button)
                        .aria_label(words::open(&file.name))
                        .focusable()
                        .focus_visible(|style| style.border_2().border_color(theme.accent))
                        .when(touch && !ready, |tile| tile.aria_busy(true))
                        .when(!touch || ready, |tile| tile.consumes_click().on_click(open))
                        .child(content);
                    match holder {
                        Some(holder) => crate::copy_picture::opens_its_menu(
                            tile,
                            picture_key,
                            holder,
                            touch,
                            cx,
                        )
                        .into_any_element(),
                        None => tile.into_any_element(),
                    }
                })
                .collect::<Vec<_>>();
            div()
                .flex()
                .gap(design::space::XXS)
                .children(cells)
                .into_any_element()
        })
        .collect::<Vec<_>>();
    div()
        .id(id)
        .w_full()
        .max_w(super::FILE_W)
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .children(rows)
        .into_any_element()
}

fn played(ladder: &Ladder, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(design::icon("circle-play", ladder.icon).text_color(theme.foreground))
}

fn video(
    chat: &Conversation,
    file: &Attachment,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let key = (file.path.clone(), file.snapshot);
    let watched = chat.watching_at(&key, Place::Gallery);
    let poster = (watched.is_none() && !chat.watch_refused.contains_key(&key))
        .then(|| chat.unwatched(file, Place::Gallery))
        .flatten();
    let Some(watching) = watched.or(poster.as_ref()) else {
        let id = "chat-gallery/file".into();
        return super::view(chat, id, file, None, Place::Gallery, cx, theme, ladder);
    };
    let heard = {
        let key = key.clone();
        cx.listener(move |chat: &mut Conversation, state: &MediaState, _, cx| {
            chat.video_state(&key, Place::Gallery, state, cx)
        })
    };
    let press = {
        let file = file.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| {
            match chat.watching_at(&key, Place::Gallery).is_some() {
                true => chat.pause_or_resume_video(cx),
                false => chat.watch_video(&file, Place::Gallery, cx),
            }
        })
    };
    let (piece, said) = match (watched.is_some(), watching.paused) {
        (false, _) => ("chat-gallery/poster", words::PLAY),
        (true, true) => ("chat-gallery/video", words::PLAY),
        (true, false) => ("chat-gallery/video", words::PAUSE),
    };
    let screen = view::video(ElementId::Name(piece.into()), watching.file.clone())
        .paused(watching.paused)
        .on_state(heard)
        .size_full();
    div()
        .id("chat-gallery/screen")
        .relative()
        .size_full()
        .role(Role::Button)
        .aria_label(said)
        .focusable()
        .on_click(press)
        .child(screen)
        .when(watching.paused, |screen| {
            screen.child(played(ladder, theme))
        })
        .into_any_element()
}

struct Tip(&'static str, Theme);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(design::space::SM)
            .py(design::space::XXS)
            .border_1()
            .border_color(self.1.border_strong)
            .bg(self.1.background)
            .text_color(self.1.foreground)
            .text_size(design::text::CAPTION)
            .child(self.0)
    }
}

fn tool(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
    enabled: bool,
    theme: &Theme,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let theme = *theme;
    let ladder = &design::POINTER;
    div()
        .id(format!("{id}/tip"))
        .tooltip(move |_, cx| cx.new(|_| Tip(label, theme)).into())
        .child(
            design::icon_button(
                id,
                design::icon(glyph, ladder.icon),
                label,
                ladder,
                &theme,
                press,
            )
            .enabled(enabled),
        )
}

fn image(
    draw: &Draw,
    picture: &crate::attach::Picture,
    name: String,
    theme: Theme,
) -> impl IntoElement + use<> {
    let dx = draw.left;
    let dy = draw.top;
    let label = name.clone();
    blob_img(picture.blobs.clone())
        .object_fit(ObjectFit::Contain)
        .absolute()
        .left(px(dx))
        .top(px(dy))
        .w(px(draw.width))
        .h(px(draw.height))
        .with_loading(move || div().size_full().bg(theme.surface).into_any_element())
        .with_fallback(move || {
            div()
                .absolute()
                .left(px((-dx).max(0.)))
                .top(px((-dy).max(0.)))
                .child(design::quiet(label.clone(), &theme))
                .into_any_element()
        })
        .id("chat-gallery/image")
        .role(Role::Image)
        .aria_label(name)
}

fn stage(
    chat: &Conversation,
    gallery: &Gallery,
    content: Option<AnyElement>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let bounds = cx.listener(|chat, bounds: &Bounds<Pixels>, _, cx| {
        chat.picture_action(Action::Bounds(*bounds), cx)
    });
    let pinch = cx.listener(|chat, event: &PinchEvent, _, cx| {
        let action = match TouchPhase::from(event.phase) {
            TouchPhase::Cancelled => Action::Leave,
            _ => Action::Pinch(event.position, event.delta),
        };
        chat.picture_action(action, cx);
    });
    let line = chat
        .layout
        .pixels(design::POINTER.body.line.unwrap_or(design::POINTER.row));
    let wheel = cx.listener(move |chat, event: &ScrollWheelEvent, _, cx| {
        let phase = TouchPhase::from(event.touch_phase);
        let action = if event.modifiers.modified() {
            Action::Leave
        } else {
            let delta = event.delta.pixel_delta(px(line));
            Action::Wheel(phase, delta.x.into(), delta.y.into())
        };
        chat.picture_action(action, cx);
    });
    let press = cx.listener(|chat, event: &MouseDownEvent, _, cx| {
        chat.picture_action(Action::Press(event.position), cx)
    });
    let drag = cx.listener(|chat, event: &MouseMoveEvent, _, cx| {
        let action = match event.pressed_button {
            Some(MouseButton::Left) => Action::Drag(event.position),
            _ => Action::Release,
        };
        chat.picture_action(action, cx);
    });
    let release =
        |chat: &mut Conversation,
         _: &MouseUpEvent,
         _: &mut Window,
         cx: &mut Context<Conversation>| chat.picture_action(Action::Release, cx);
    let hover = cx.listener(|chat, inside: &bool, _, cx| {
        if !inside {
            chat.picture_action(Action::Leave, cx);
        }
    });
    let stage = div()
        .id("chat-gallery/stage")
        .role(Role::Group)
        .aria_label(gallery.file().name.clone())
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(theme.surface_raised)
        .on_scroll_wheel(wheel)
        .on_pinch(pinch)
        .on_hover(hover)
        .when(gallery.zoomed(), |stage| {
            let cursor = if gallery.dragging() {
                view::CursorStyle::ClosedHand
            } else {
                view::CursorStyle::OpenHand
            };
            stage
                .cursor(cursor)
                .on_mouse_down(MouseButton::Left, press)
                .on_mouse_move(drag)
                .on_mouse_up(MouseButton::Left, cx.listener(release))
                .on_mouse_up_out(MouseButton::Left, cx.listener(release))
        })
        .children(content);
    sensor("chat-gallery/room", stage)
        .flex_1()
        .min_h_0()
        .w_full()
        .on_bounds(bounds)
}

fn keys(event: &KeyDownEvent) -> Option<Action> {
    let key = &event.keystroke;
    let mut modifiers = key.modifiers;
    let shift = modifiers.shift;
    modifiers.shift = false;
    if modifiers.modified() {
        return None;
    }
    match key.key.as_str() {
        "+" => Some(Action::Grow),
        "=" if shift => Some(Action::Grow),
        _ if shift => None,
        "-" => Some(Action::Shrink),
        "0" => Some(Action::Fit),
        "left" => Some(Action::Arrow(Direction::Left, event.is_held)),
        "right" => Some(Action::Arrow(Direction::Right, event.is_held)),
        "up" => Some(Action::Arrow(Direction::Up, event.is_held)),
        "down" => Some(Action::Arrow(Direction::Down, event.is_held)),
        _ => None,
    }
}

pub(crate) fn whole(
    chat: &Conversation,
    gallery: &Gallery,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let file = gallery.file();
    let shown = chat.shown_files.get(&(file.path.clone(), file.snapshot));
    let picture = shown.and_then(|s| s.picture.as_ref());
    let draw = picture.and_then(|p| gallery.draw(p.size));
    let content = match (picture, chat.plays_video(file)) {
        (Some(picture), _) => draw
            .as_ref()
            .map(|d| image(d, picture, file.name.clone(), *theme).into_any_element()),
        (None, true) => Some(video(chat, file, cx, theme, ladder)),
        (None, false) => Some(super::view(
            chat,
            "chat-gallery/file".into(),
            file,
            None,
            Place::Gallery,
            cx,
            theme,
            ladder,
        )),
    };
    let single = gallery.files.len() == 1;
    let press =
        |action| cx.listener(move |chat, _: &ClickEvent, _, cx| chat.picture_action(action, cx));
    let close = cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.enlarge(None);
        cx.notify();
    });
    let bar = || {
        div()
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .px(design::space::LG)
            .py(design::space::SM)
    };
    let header = bar()
        .child(div().flex_1().min_w_0().truncate().child(file.name.clone()))
        .when(!single, |head| {
            head.child(tool(
                "chat-gallery/previous",
                "chevron-left",
                words::PREVIOUS_FILE,
                gallery.can_step(Step::Previous),
                theme,
                press(Action::Select(Step::Previous)),
            ))
            .child(div().child(format!(
                "{} / {}",
                gallery.selected + 1,
                gallery.files.len()
            )))
            .child(tool(
                "chat-gallery/next",
                "chevron-right",
                words::NEXT_FILE,
                gallery.can_step(Step::Next),
                theme,
                press(Action::Select(Step::Next)),
            ))
            .child(div().flex_1())
        })
        .child(tool(
            "chat-gallery/close",
            "x",
            words::CLOSE_GALLERY,
            true,
            theme,
            close,
        ));
    let scale = draw.as_ref().map(|draw| {
        let factor = format!("{:.2}", draw.factor);
        format!("{}×", factor.trim_end_matches('0').trim_end_matches('.'))
    });
    let zoom = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(tool(
            "chat-gallery/shrink",
            "minus",
            words::ZOOM_OUT,
            gallery.zoomed(),
            theme,
            press(Action::Shrink),
        ))
        .child(div().children(scale))
        .child(tool(
            "chat-gallery/grow",
            "plus",
            words::ZOOM_IN,
            draw.is_some(),
            theme,
            press(Action::Grow),
        ))
        .child(
            super::button(
                "chat-gallery/fit",
                words::FIT,
                ladder,
                theme,
                press(Action::Fit),
            )
            .enabled(gallery.zoomed()),
        );
    let save = {
        let file = file.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| chat.save_file(&file, cx))
    };
    let footer = bar()
        .flex_wrap()
        .when(picture.is_some(), |footer| footer.child(zoom))
        .child(div().flex_1())
        .child(
            super::button("chat-gallery/save", words::SAVE, ladder, theme, save)
                .enabled(shown.is_some_and(|s| s.chunks.is_some())),
        )
        .when(single, |footer| {
            let path = file.path.clone();
            let open =
                cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_in_files(&path, cx));
            footer.child(super::button(
                "chat-picture/open",
                words::OPEN_IN_FILES,
                ladder,
                theme,
                open,
            ))
        });
    let key = cx.listener(|chat, event: &KeyDownEvent, _, cx| {
        if let Some(action) = keys(event) {
            chat.picture_action(action, cx);
        }
    });
    div()
        .id("chat-gallery")
        .role(Role::Group)
        .aria_label(file.name.clone())
        .size_full()
        .flex()
        .flex_col()
        .focusable()
        .on_key_down(key)
        .consumes_keys([
            "left", "right", "up", "down", "+", "shift-+", "shift-=", "-", "0",
        ])
        .child(header)
        .child(stage(chat, gallery, content, cx, theme))
        .child(footer)
        .into_any_element()
}
