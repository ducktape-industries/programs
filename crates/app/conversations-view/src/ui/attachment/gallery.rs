//! Shared message thumbnails and image-gallery overlay.
use crate::attach::gallery::{Gallery, Step};
use crate::copy_picture::Holder;
use crate::{Conversation, words};
use conversations::message::Attachment;
use view::design::Ladder;
use view::prelude::*;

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
                    let picture = chat
                        .shown_files
                        .get(&(file.path.clone(), file.snapshot))
                        .and_then(|shown| shown.picture.as_ref());
                    let content = match picture {
                        Some(picture) => {
                            super::drawn(picture, thumbnail(), file.name.clone(), theme)
                                .max_w_full()
                                .id(format!("{key}/picture"))
                                .into_any_element()
                        }
                        None => {
                            let unread = chat.unread_files.get(&(file.path.clone(), file.snapshot));
                            let status = match unread.map(|(_, state)| state) {
                                Some(crate::attach::Unread::Absent) => words::FILE_MISSING,
                                Some(
                                    crate::attach::Unread::Failed | crate::attach::Unread::Refused,
                                ) => words::FILE_FAILED,
                                _ => words::OPENING,
                            };
                            div()
                                .flex()
                                .flex_col()
                                .child(file.name.clone())
                                .child(status)
                                .into_any_element()
                        }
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

pub(crate) fn whole(
    chat: &Conversation,
    gallery: &Gallery,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let file = gallery.file();
    let shown = chat.shown_files.get(&(file.path.clone(), file.snapshot));
    let picture = shown.and_then(|shown| shown.picture.as_ref());
    let inset = 2. * f32::from(super::INSET);
    let bar = 2. * chat.layout.pixels(ladder.hit + design::space::SM);
    let (width, height) = chat.layout.viewport;
    let image = match picture {
        Some(picture) => super::drawn(
            picture,
            (width - inset, height - inset - bar),
            file.name.clone(),
            *theme,
        )
        .id("chat-gallery/image")
        .role(Role::Image)
        .aria_label(file.name.clone())
        .into_any_element(),
        None => super::view(
            chat,
            "chat-gallery/file".into(),
            file,
            None,
            cx,
            theme,
            ladder,
        ),
    };
    let previous = cx.listener(|chat, _: &ClickEvent, _, cx| chat.gallery_step(Step::Previous, cx));
    let next = cx.listener(|chat, _: &ClickEvent, _, cx| chat.gallery_step(Step::Next, cx));
    let close = cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.enlarged = None;
        cx.notify();
    });
    let save = {
        let file = file.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| chat.save_file(&file, cx))
    };
    let keys = cx.listener(|chat, event: &KeyDownEvent, _, cx| {
        let step = match event.keystroke.key.as_str() {
            "left" => Step::Previous,
            "right" => Step::Next,
            _ => return,
        };
        chat.gallery_step(step, cx);
    });
    let pan = cx.listener(|chat, event: &ScrollWheelEvent, _, cx| chat.gallery_pan(event, cx));
    let header = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(
            design::icon_button(
                "chat-gallery/previous",
                design::icon("chevron-left", ladder.icon),
                words::PREVIOUS_IMAGE,
                ladder,
                theme,
                previous,
            )
            .enabled(gallery.can_step(Step::Previous)),
        )
        .child(div().child(format!(
            "{} / {}",
            gallery.selected + 1,
            gallery.files.len()
        )))
        .child(
            design::icon_button(
                "chat-gallery/next",
                design::icon("chevron-right", ladder.icon),
                words::NEXT_IMAGE,
                ladder,
                theme,
                next,
            )
            .enabled(gallery.can_step(Step::Next)),
        )
        .child(design::icon_button(
            "chat-gallery/close",
            design::icon("x", ladder.icon),
            words::CLOSE_GALLERY,
            ladder,
            theme,
            close,
        ));
    div()
        .id("chat-gallery")
        .role(Role::Group)
        .aria_label(file.name.clone())
        .flex()
        .flex_col()
        .items_center()
        .gap(design::space::SM)
        .focusable()
        .on_key_down(keys)
        .on_scroll_wheel(pan)
        .child(header)
        .child(image)
        .child(
            super::button("chat-gallery/save", words::SAVE, ladder, theme, save)
                .enabled(shown.is_some_and(|shown| shown.chunks.is_some())),
        )
        .into_any_element()
}
