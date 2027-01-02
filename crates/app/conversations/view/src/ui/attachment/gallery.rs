//! What a conversation's gallery draws beside its pictures: a video played where it stands, and any
//! other file as its card.
use super::{Place, button, film};
use crate::attach::gallery::{Attached, Gallery, seen};
use crate::attach::{Enlarged, key_of};
use crate::composer::attachments::is_on_its_way;
use crate::{Conversation, words};
use conversations_contract::SealedFile;
use conversations_contract::message::Attachment;
use gallery_view::{Action, Saving, Viewing};
use view::design::{Ladder, PlayAct, play_line};
use view::prelude::*;

/// The mark over a video that stands, saying a press plays it: its glyph on a ground of its own,
/// since the picture under it may be any colour.
pub(super) fn played(ladder: &Ladder, theme: &Theme) -> impl IntoElement + use<> {
    let disc = div()
        .flex()
        .items_center()
        .justify_center()
        .size(design::rem(40.))
        .rounded_full()
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .text_color(theme.foreground)
        .child(design::icon("play", ladder.icon));
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(disc)
}

fn card(
    chat: &Conversation,
    file: &Attachment,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = "chat-gallery/file".into();
    super::view(chat, id, file, None, None, cx, theme, ladder)
}

fn video(
    chat: &Conversation,
    file: &Attachment,
    front: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let files = chat.files();
    let watching = files
        .watching_at(&key_of(file), Place::Gallery)
        .filter(|_| front);
    let screen = match watching {
        Some(watching) => film::player(watching, cx),
        None => {
            let Some(poster) = files.poster(file) else {
                return card(chat, file, cx, theme, ladder);
            };
            film::poster("chat-gallery", file, poster, cx)
        }
    };
    let press = {
        let file = file.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| {
            chat.files_held()
                .update(cx, |files, cx| files.press_video(&file, None, cx))
        })
    };
    let stands = watching.is_none_or(|watching| watching.played.stands());
    div()
        .id("chat-gallery/screen")
        .relative()
        .size_full()
        .when(front, |screen| {
            screen
                .role(Role::Button)
                .aria_label(film::label(file, watching))
                .focusable()
                .focus_visible(|style| style.border_2().border_color(theme.accent))
                .on_click(press)
                .consumes_click()
        })
        .child(screen)
        .when(stands, |screen| screen.child(played(ladder, theme)))
        .into_any_element()
}

pub(super) fn wide_film(
    chat: &Conversation,
    gallery: &Gallery,
    cx: &mut Context<Conversation>,
    ladder: &Ladder,
) -> Option<view::Stateful<view::Div>> {
    let file = seen(gallery);
    let files = chat.files();
    let watching = files.watching_at(&key_of(file), Place::Gallery)?;
    let turned = ladder.touch && cx.measure(|room| room.width > room.height);
    if !turned {
        return None;
    }
    let theme = &Theme::dark();
    let screen = video(chat, file, true, cx, theme, ladder);
    let whole = div()
        .id("gallery")
        .relative()
        .size_full()
        .role(Role::Group)
        .aria_label(file.name.clone())
        .full_bleed(view::wire::FullBleed { dark: true })
        .bg(hsla(0., 0., 0., 1.))
        .text_color(theme.foreground)
        .child(screen);
    let saving = chat.saving(gallery, cx);
    let controls = watching.played.stands() || saving.refused.is_some();
    if !controls {
        return Some(whole);
    }
    let closed = cx.listener(|chat: &mut Conversation, _: &ClickEvent, _, cx| chat.close(cx));
    let close = design::icon_button(
        "gallery/close",
        design::icon("x", ladder.icon),
        say!(close),
        ladder,
        theme,
        closed,
    );
    let name = words::does_to(&words::DOWNLOAD, &file.name);
    let glyph = design::done_icon(
        "download",
        words::downloaded(&file.name),
        saving.saved,
        ladder.icon,
        theme,
    );
    let save = cx.listener(|chat: &mut Conversation, _: &ClickEvent, _, cx| chat.save(cx));
    let save = design::icon_button("gallery/save", glyph, name, ladder, theme, save)
        .enabled(saving.is_held)
        .busy(saving.is_under_way);
    let head = div()
        .absolute()
        .left_0()
        .top_0()
        .w_full()
        .flex()
        .items_center()
        .bg(theme.background)
        .px(design::space::SM)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(saving.refused.unwrap_or_else(|| file.name.clone())),
        )
        .child(save)
        .child(close);
    let line = chat.line_instead(gallery, cx, theme, ladder).map(|line| {
        div()
            .absolute()
            .left_0()
            .bottom_0()
            .w_full()
            .flex()
            .bg(theme.background)
            .px(design::space::SM)
            .child(line)
    });
    Some(whole.child(head).children(line))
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
            is_held: self.files().has_chunks(file),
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
            true => video(self, file, at == gallery.selected(), cx, theme, ladder),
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
        let line = play_line(
            "chat-gallery/play",
            watching.piece(),
            &watching.played,
            does,
        )?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_play_mark_stands_on_a_ground_of_its_own() {
        for theme in [Theme::light(), Theme::dark()] {
            let (node, styles, _) =
                view::testing::lower::<(), _>(|_| played(&view::design::POINTER, &theme));
            let disc = &styles[node.children()[0].style().expect("a styled node")];
            assert_eq!(disc.background, Some(theme.background.into()));
            assert_eq!(disc.text.color, Some(theme.foreground));
        }
    }
}
