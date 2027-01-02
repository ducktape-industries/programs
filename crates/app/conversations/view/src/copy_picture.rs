//! Copy image: a picture a message carries onto the clipboard (`clipboard.image`), from the message's
//! menu: the one the menu was opened on (`pressed_on`), else the only one.
use conversations_contract::message::Attachment;
use view::prelude::*;
use view::wire::NodeKind;

use crate::attach::key_of;
use crate::pressed_on::PressedOn;
use crate::{Conversation, Pane, words};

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
                chat.host_reads_pages = has(<view::methods::LinkPage as Method>::KIND);
                let draws = |node| hosted.as_ref().is_some_and(|hosted| hosted.draws(node));
                chat.host_draws_embeds = draws(NodeKind::Embed);
                chat.host_plays_voices = draws(NodeKind::Sound);
                let can = |able: fn(&Hosted) -> bool| hosted.as_ref().is_some_and(able);
                chat.host_seals_files = Some(can(Hosted::seals_files));
                chat.host_keeps_voices = can(Hosted::records_takes);
                chat.host_draws_tokens = can(Hosted::draws_field_tokens);
                chat.host_draws_ranges = can(Hosted::draws_text_ranges);
                chat.host_selects_where_only_read = can(Hosted::selects_where_only_read);
                chat.drafts.box_code(can(Hosted::draws_code_blocks));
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
            .menu_picture()
            .and_then(|picture| pictures.iter().find(|file| key_of(file) == *picture));
        match (pressed, pictures.as_slice()) {
            (Some(file), _) => Some(file.clone()),
            (None, [only]) if !matches!(self.menu_on, Some(PressedOn::Link(_))) => {
                Some(only.clone())
            }
            (None, _) => None,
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
        self.copying(ask, words::copied(&words::IMAGE), cx);
    }
}
