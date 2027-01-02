//! What plays on a file's page. A video's screen is its first picture until a press plays it, a press
//! again pauses or resumes it, and the host's refusal to play it closes it; a press on a refused video
//! plays it again. On a phone what the page cannot play opens in the device's viewer: on the same press
//! while it has shown no picture, on the next one after that. A picture that moves plays by itself. Of
//! both, how far they are is kept here.
use files_contract::BlobId;
use view::design::{self, PlayAct, PlayTold, Played};
use view::file_preview::Shows;
use view::methods::{FilePreview, PreviewFiles, SaveFile};
use view::prelude::*;
use view::wire::NodeKind;

use crate::Files;

struct Watching {
    content: BlobId,
    played: Played,
    /// The file, while the press that asked for it still stands on a phone: should it show no
    /// picture, that press opens it in the device's viewer.
    tap: Option<SaveFile>,
}

/// The video of a file's page, each by its content: the one playing and the one the host refused.
#[derive(Default)]
pub(crate) struct Video {
    pub(crate) is_drawn_here: bool,
    watching: Option<Watching>,
    refused: Option<(BlobId, String)>,
    /// The video a phone's page could not play, which a press hands to the device's viewer.
    for_viewer: Option<BlobId>,
    /// The video the device's viewer was asked for and has not answered.
    opening: Option<BlobId>,
    moving: Option<(BlobId, Played)>,
}

impl Video {
    pub(crate) fn watched(&self, content: BlobId) -> Option<&Played> {
        let watching = self.watching.as_ref()?;
        (watching.content == content).then_some(&watching.played)
    }

    fn here(&mut self, content: BlobId) -> Option<&mut Watching> {
        let watching = self.watching.as_mut()?;
        (watching.content == content).then_some(watching)
    }

    pub(crate) fn is_opening(&self, content: BlobId) -> bool {
        self.opening == Some(content)
    }

    /// The person went on to something else, so what cannot play says why and opens nothing.
    pub(crate) fn leave_tap(&mut self) {
        if let Some(watching) = &mut self.watching {
            watching.tap = None;
        }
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

    fn press(&mut self, content: BlobId, tap: Option<SaveFile>) {
        let _ = (self.refused).take_if(|(refused, _)| *refused == content);
        if let Some(watching) = self.here(content) {
            watching.tap = None;
            watching.played.does(PlayAct::PlayOrPause);
            return;
        }
        self.watching = Some(Watching {
            content,
            played: Played::asked_for(),
            tap,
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

    pub(crate) fn press_video(&mut self, file: SaveFile, content: BlobId, cx: &mut Context<Self>) {
        if cx.touch() && self.video.for_viewer == Some(content) {
            self.open_in_viewer(file, content, cx);
            return;
        }
        let tap = cx.touch().then_some(file);
        self.video.press(content, tap);
        cx.notify();
    }

    /// Hands a video to the device's viewer, which waits for the whole of it. A host that wants a
    /// fresher press says so, and the next one on the video comes straight here.
    fn open_in_viewer(&mut self, file: SaveFile, content: BlobId, cx: &mut Context<Self>) {
        if self.video.is_opening(content) {
            return;
        }
        let _ = (self.video.refused).take_if(|(refused, _)| *refused == content);
        self.video.opening = Some(content);
        let ask = cx
            .host()
            .ask::<FilePreview>(PreviewFiles::new(vec![file], 0));
        cx.land(ask, move |view, opened, cx| {
            let _ = (view.video.opening).take_if(|opening| *opening == content);
            if let Err(refusal) = opened {
                let why = match view::host::needs_press(&refusal) {
                    true => say!(open_to_try_again).to_owned(),
                    false => design::sentence(&refusal),
                };
                view.video.refused = Some((content, why));
            }
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn play_video(&mut self, content: BlobId, act: PlayAct, cx: &mut Context<Self>) {
        let here = self.video.here(content);
        let told = here.is_some_and(|watching| {
            if !matches!(act, PlayAct::Laid { .. }) {
                watching.tap = None;
            }
            watching.played.does(act)
        });
        if told {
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

    /// What the still or the player of a video says. A still speaks while nothing plays and not for
    /// a video the device's viewer has; a player only while it is the one watched.
    pub(crate) fn video_state(
        &mut self,
        content: BlobId,
        of_player: bool,
        state: &MediaState,
        cx: &mut Context<Self>,
    ) {
        let is_watched = self.video.here(content).is_some();
        if of_player != is_watched || (!of_player && self.video.for_viewer == Some(content)) {
            return;
        }
        let mut here = self.video.here(content);
        let told = (here.as_mut()).map(|watching| {
            let told = watching.played.told(state);
            (told, watching.played.moves())
        });
        let tap = match state.status {
            MediaStatus::Starting => None,
            _ => here.and_then(|watching| watching.tap.take()),
        };
        if told.is_some_and(|(told, _)| told != PlayTold::Nothing) {
            cx.notify();
        }
        let cannot_play = matches!(state.status, MediaStatus::Unsupported | MediaStatus::Failed);
        if cannot_play && cx.touch() {
            self.video.for_viewer = Some(content);
            if let Some(file) = tap {
                self.video.end(content, None);
                self.open_in_viewer(file, content, cx);
                return;
            }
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
