//! Copy image: a picture a message carries onto the clipboard (`clipboard.image`), from the message's
//! menu; a right press or a long press on one picture opens the menu that copies that one.
use conversations_contract::message::Attachment;
use view::prelude::*;
use view::wire::NodeKind;
use view::{Div, Stateful};

use crate::attach::{FileKey, key_of};
use crate::message::ChatMessage;
use crate::{Conversation, Mode, Pane, words};

pub(crate) type Holder = (Pane, u64, u32);

pub(crate) fn holder(pane: Pane, message: &ChatMessage) -> Option<Holder> {
    (!message.pending && !message.deleted && message.seq > 0).then_some((
        pane,
        message.seq,
        message.rev,
    ))
}

impl Conversation {
    pub(crate) fn learn_hosted(&mut self, cx: &mut Context<Self>) {
        let hosted = cx.host().hosted();
        cx.spawn(async move |this, cx| {
            let hosted = hosted.await;
            let _ = this.update(cx, |chat, cx| {
                let has = |kind| hosted.as_ref().is_some_and(|hosted| hosted.has(kind));
                chat.reads
                    .offered(has(<view::methods::WatchReadParts as Method>::KIND));
                chat.host_copies_pictures = has(<ClipboardImage as Method>::KIND);
                chat.host_reads_links = has(<view::methods::LinkRead as Method>::KIND);
                let draws = |node| hosted.as_ref().is_some_and(|hosted| hosted.draws(node));
                chat.host_draws_embeds = draws(NodeKind::Embed);
                chat.host_plays_voices = draws(NodeKind::Sound);
                let can = |able: fn(&Hosted) -> bool| hosted.as_ref().is_some_and(able);
                chat.host_keeps_voices = can(Hosted::records_takes);
                chat.host_draws_tokens = can(Hosted::draws_field_tokens);
                let mut files = chat.files_mut();
                files.host_plays_videos = draws(NodeKind::Video);
                files.host_shrinks_pictures = has(<FileShrink as Method>::KIND);
                files.shows = Some(view::file_preview::Shows::of(hosted.as_ref()));
                drop(files);
                cx.notify();
            });
        })
        .detach();
    }

    fn holds_picture(&self, pane: Pane, seq: u64, picture: &FileKey) -> bool {
        self.kept_files(pane, seq)
            .iter()
            .any(|file| key_of(file) == *picture)
    }

    fn copyable_pictures(&self, pane: Pane, seq: u64) -> Vec<Attachment> {
        let files = self.files();
        self.kept_files(pane, seq)
            .into_iter()
            .filter(|file| {
                files
                    .shown(file)
                    .is_some_and(|shown| shown.picture.is_some() && shown.chunks.is_some())
            })
            .collect()
    }

    pub(crate) fn picture_to_copy(&self, pane: Pane, seq: u64) -> Option<Attachment> {
        if !self.host_copies_pictures {
            return None;
        }
        let pictures = self.copyable_pictures(pane, seq);
        let pressed = self
            .menu_picture
            .as_ref()
            .and_then(|picture| pictures.iter().find(|file| key_of(file) == *picture));
        match (pressed, pictures.as_slice()) {
            (Some(file), _) => Some(file.clone()),
            (None, [only]) => Some(only.clone()),
            (None, _) => None,
        }
    }

    pub(crate) fn pressed_a_picture(&self) -> bool {
        self.menu_picture.is_some()
    }

    pub(crate) fn settle_menu_picture(&mut self, pane: Pane, seq: u64, reopened: bool) {
        if !reopened {
            self.menu_picture = None;
        }
        let pressed = self.picture_pressed_for_menu.take();
        if let Some(picture) = pressed.filter(|picture| self.holds_picture(pane, seq, picture)) {
            self.menu_picture = Some(picture);
        }
    }

    pub(crate) fn press_picture(
        &mut self,
        picture: FileKey,
        (pane, seq, rev): Holder,
        at: Option<(f32, f32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let open = (self.menu.as_ref()).is_some_and(|menu| {
            let chosen = matches!(menu.mode, Mode::More | Mode::Lifted);
            chosen && menu.pane == pane && menu.seq == seq
        });
        if open && self.holds_picture(pane, seq, &picture) {
            self.menu_picture = Some(picture);
            return;
        }
        self.picture_pressed_for_menu = Some(picture);
        match at {
            Some(at) => {
                self.layout.press = at;
                self.open_menu(
                    pane,
                    seq,
                    rev,
                    Mode::More,
                    self.layout.pressed(),
                    window,
                    cx,
                );
                self.menu_at_pointer = self
                    .menu
                    .as_ref()
                    .is_some_and(|menu| menu.seq == seq && menu.mode == Mode::More);
            }
            None => {
                self.show_menu(pane, seq, rev, Mode::Lifted, self.layout.pressed(), cx);
            }
        }
    }

    pub(crate) fn copy_picture(&mut self, file: Attachment, cx: &mut Context<Self>) {
        self.close_menu();
        let chunks = self.files().chunks(&file);
        let Some(blobs) = chunks else {
            return;
        };
        let ask = cx.host().ask::<ClipboardImage>(SaveFile {
            name: file.name,
            blobs,
        });
        cx.spawn(async move |this, cx| {
            let answer = ask.await;
            let _ = this.update(cx, |chat, cx| {
                match answer {
                    Ok(()) => chat.confirmation = words::COPIED_IMAGE.into(),
                    Err(refusal) => chat.notice = design::sentence(&refusal),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

pub(crate) fn opens_its_menu(
    picture_box: Stateful<Div>,
    picture: FileKey,
    holder: Holder,
    touch: bool,
    cx: &mut Context<Conversation>,
) -> Stateful<Div> {
    match touch {
        true => {
            picture_box.on_aux_click(cx.listener(move |chat, event: &ClickEvent, window, cx| {
                chat.layout.press_at(event.position());
                chat.press_picture(picture.clone(), holder, None, window, cx)
            }))
        }
        false => picture_box.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |chat, event: &MouseDownEvent, window, cx| {
                let at = (event.position.x.into(), event.position.y.into());
                chat.press_picture(picture.clone(), holder, Some(at), window, cx)
            }),
        ),
    }
}
