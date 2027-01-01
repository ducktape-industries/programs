//! What a conversation's gallery draws beside its pictures: a video played where it stands, and any
//! other file as its card.
use super::{Place, button};
use crate::attach::Enlarged;
use crate::attach::gallery::{Attached, Gallery, seen};
use crate::composer::attachments::is_on_its_way;
use crate::{Conversation, words};
use conversations_contract::SealedFile;
use conversations_contract::message::Attachment;
use gallery_view::{Action, Saving, Viewing};
use view::design::{Ladder, PlayAct, play_line};
use view::prelude::*;

const WATCHED: &str = "chat-gallery/video";

pub(super) fn played(ladder: &Ladder, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(design::icon("circle-play", ladder.icon).text_color(theme.foreground))
}

fn card(
    chat: &Conversation,
    file: &Attachment,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = "chat-gallery/file".into();
    super::view(chat, id, file, None, Place::Gallery, cx, theme, ladder)
}

fn video(
    chat: &Conversation,
    file: &Attachment,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let key = (file.path.clone(), file.snapshot);
    let files = chat.files();
    let watched = files.watching_at(&key, Place::Gallery);
    let poster = match watched {
        Some(_) => None,
        None => files.poster(file, Place::Gallery),
    };
    let Some(watching) = watched.or(poster.as_ref()) else {
        return card(chat, file, cx, theme, ladder);
    };
    let heard = {
        let key = key.clone();
        cx.listener(move |chat: &mut Conversation, state: &MediaState, _, cx| {
            chat.files_held().update(cx, |files, cx| {
                files.video_state(&key, Place::Gallery, state, cx)
            })
        })
    };
    let press = {
        let file = file.clone();
        let touch = ladder.touch;
        cx.listener(move |chat, _: &ClickEvent, _, cx| {
            let watched = chat.files().watching_at(&key, Place::Gallery).is_some();
            match (touch, watched) {
                (true, _) => chat.preview_gallery(vec![file.clone()], 0, cx),
                (false, true) => chat
                    .files_held()
                    .update(cx, |files, cx| files.play_video(PlayAct::PlayOrPause, cx)),
                (false, false) => chat
                    .files_held()
                    .update(cx, |files, cx| files.watch_video(&file, Place::Gallery, cx)),
            }
        })
    };
    let is_opening = chat.is_opening(file);
    let stands = watching.played.stands();
    let (piece, said) = match (watched.is_some(), stands) {
        (false, _) => ("chat-gallery/poster", words::PLAY),
        (true, true) => (WATCHED, words::PLAY),
        (true, false) => (WATCHED, words::PAUSE),
    };
    let video = view::video(ElementId::Name(piece.into()), watching.file.clone());
    let screen = watching.played.of_a_video(video, heard).size_full();
    div()
        .id("chat-gallery/screen")
        .relative()
        .size_full()
        .role(Role::Button)
        .aria_label(words::does_to(&said, &file.name))
        .focusable()
        .focus_visible(|style| style.border_2().border_color(theme.accent))
        .on_click(press)
        .child(screen)
        .when(stands, |screen| screen.child(played(ladder, theme)))
        .children(is_opening.then(|| super::opening("chat-gallery", theme, ladder)))
        .into_any_element()
}

fn save_of(file: &Attachment) -> String {
    format!("chat-gallery/save/{}", file.path)
}

impl Viewing for Conversation {
    type Pages = Attached;

    fn act(&mut self, action: Action, cx: &mut Context<Self>) {
        self.picture_action(action, cx);
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.enlarge(None);
        cx.notify();
    }

    fn gallery(&self) -> Option<Entity<Gallery>> {
        match &self.enlarged {
            Some(Enlarged::Gallery(gallery)) => Some(gallery.clone()),
            Some(Enlarged::Face { .. }) | None => None,
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(Enlarged::Gallery(gallery)) = &self.enlarged else {
            return;
        };
        let file = seen(&gallery.get()).clone();
        self.save_file(&file, save_of(&file), cx);
    }

    fn saving(&self, gallery: &Gallery, cx: &App) -> Saving {
        let file = seen(gallery);
        let unsaved = gallery.pages.unsaved.as_ref();
        let refused = unsaved.filter(|((path, at), _)| (path, at) == (&file.path, &file.snapshot));
        Saving {
            is_held: self.files().chunks(file).is_some(),
            is_under_way: self.is_downloading(file),
            saved: self.answers.of(&save_of(file), cx),
            refused: refused.map(|(_, why)| why.clone()),
        }
    }

    fn instead(
        &self,
        gallery: &Gallery,
        at: usize,
        cx: &mut Context<Self>,
        theme: &Theme,
        ladder: &Ladder,
    ) -> Option<AnyElement> {
        let file = &gallery.pages.files[at];
        let plays = self.files().plays_video(file);
        Some(match plays {
            true => video(self, file, cx, theme, ladder),
            false => card(self, file, cx, theme, ladder),
        })
    }

    fn line_instead(
        &self,
        gallery: &Gallery,
        cx: &mut Context<Self>,
        theme: &Theme,
        ladder: &Ladder,
    ) -> Option<AnyElement> {
        let file = seen(gallery);
        let key = (file.path.clone(), file.snapshot);
        let does = cx.listener(|chat: &mut Self, act: &PlayAct, _, cx| {
            (chat.files_held()).update(cx, |files, cx| files.play_video(act.clone(), cx))
        });
        let files = self.files();
        let watching = files.watching_at(&key, Place::Gallery)?;
        let line = play_line("chat-gallery/play", WATCHED, &watching.played, does)?;
        Some(line.in_a_row(ladder, theme).into_any_element())
    }

    fn beside_download(
        &self,
        gallery: &Gallery,
        cx: &mut Context<Self>,
        theme: &Theme,
        ladder: &Ladder,
    ) -> Option<AnyElement> {
        let file = seen(gallery).clone();
        let is_in_files = !is_on_its_way(&file) && SealedFile::named_by(&file).is_none();
        let leads_there = is_in_files && gallery.count() == 1;
        leads_there.then(|| {
            let open =
                cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_in_files(&file, cx));
            let label = words::OPEN_IN_FILES;
            button("chat-picture/open", label, ladder, theme, open).into_any_element()
        })
    }
}
