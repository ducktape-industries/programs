//! What plays on a file's page. A video's screen is its first picture until a press plays it, a press
//! again pauses or resumes it, and the host's refusal to play it closes it; a press on a refused video
//! plays it again. A picture that moves plays by itself. Of both, how far they are is kept here.
use files_contract::BlobId;
use view::design::{PlayAct, PlayTold, Played};
use view::file_preview::Shows;
use view::prelude::*;
use view::wire::NodeKind;

use crate::Files;

struct Watching {
    content: BlobId,
    played: Played,
}

/// The video of a file's page, each by its content: the one playing and the one the host refused.
#[derive(Default)]
pub(crate) struct Video {
    pub(crate) is_drawn_here: bool,
    watching: Option<Watching>,
    refused: Option<(BlobId, String)>,
    moving: Option<(BlobId, Played)>,
}

impl Video {
    pub(crate) fn watched(&self, content: BlobId) -> Option<&Played> {
        let watching = self.watching.as_ref()?;
        (watching.content == content).then_some(&watching.played)
    }

    fn here(&mut self, content: BlobId) -> Option<&mut Played> {
        let watching = self.watching.as_mut()?;
        (watching.content == content).then_some(&mut watching.played)
    }

    pub(crate) fn picture(&self, content: BlobId) -> Played {
        let moving = self.moving.as_ref();
        let here = moving.filter(|(picture, _)| *picture == content);
        here.map(|(_, played)| played.clone()).unwrap_or_default()
    }

    pub(crate) fn refusal(&self, content: BlobId) -> Option<String> {
        let (refused, sentence) = self.refused.as_ref()?;
        (*refused == content).then(|| sentence.clone())
    }

    fn press(&mut self, content: BlobId) {
        let _ = (self.refused).take_if(|(refused, _)| *refused == content);
        if let Some(played) = self.here(content) {
            played.does(PlayAct::PlayOrPause);
            return;
        }
        self.watching = Some(Watching {
            content,
            played: Played::asked_for(),
        });
    }

    fn end(&mut self, content: BlobId, refused: Option<String>) {
        let _ = (self.watching).take_if(|watching| watching.content == content);
        if let Some(sentence) = refused {
            self.refused = Some((content, sentence));
        }
    }
}

impl Files {
    pub(crate) fn learn_hosted(&mut self, cx: &mut Context<Self>) {
        let hosted = cx.host().hosted();
        cx.spawn(async move |this, cx| {
            let hosted = hosted.await;
            let _ = this.update(cx, |view, cx| {
                view.video.is_drawn_here = hosted
                    .as_ref()
                    .is_some_and(|hosted| hosted.draws(NodeKind::Video));
                let shows = Shows::of(hosted.as_ref());
                if view.shows != shows {
                    view.shows = shows;
                    view.reread_file(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn press_video(&mut self, content: BlobId, cx: &mut Context<Self>) {
        self.video.press(content);
        cx.notify();
    }

    pub(crate) fn play_video(&mut self, content: BlobId, act: PlayAct, cx: &mut Context<Self>) {
        let here = self.video.here(content);
        if here.is_some_and(|played| played.does(act)) {
            cx.notify();
        }
    }

    pub(crate) fn play_picture(&mut self, act: PlayAct, cx: &mut Context<Self>) {
        let moving = self.video.moving.as_mut();
        if moving.is_some_and(|(_, played)| played.does(act)) {
            cx.notify();
        }
    }

    pub(crate) fn picture_told(
        &mut self,
        content: BlobId,
        state: &MediaState,
        cx: &mut Context<Self>,
    ) {
        let mut played = self.video.picture(content);
        let told = played.told(state);
        self.video.moving = Some((content, played));
        if told != PlayTold::Nothing {
            cx.notify();
        }
    }

    pub(crate) fn video_state(
        &mut self,
        content: BlobId,
        state: &MediaState,
        cx: &mut Context<Self>,
    ) {
        let here = self.video.here(content);
        let told = here.map(|played| (played.told(state), played.moves()));
        if told.is_some_and(|(told, _)| told != PlayTold::Nothing) {
            cx.notify();
        }
        let stands_at_its_end = told.is_some_and(|(_, moves)| moves);
        let refused = match &state.status {
            MediaStatus::Starting | MediaStatus::Live => return,
            MediaStatus::Gone if stands_at_its_end => return,
            MediaStatus::Gone => None,
            MediaStatus::Unsupported => Some(say!(this_device_doesnt_play_videos).to_owned()),
            MediaStatus::Failed
            | MediaStatus::Denied
            | MediaStatus::Busy
            | MediaStatus::NoDevice => Some(match state.detail.is_empty() {
                true => say!(video_didnt_play).to_owned(),
                false => state.detail.clone(),
            }),
        };
        self.video.end(content, refused);
        cx.notify();
    }
}
