//! A video file's screen: its first picture until a press plays it, a press again pauses or
//! resumes it, and its end or the host's refusal to play it closes it; a press on a refused video
//! plays it again.
use files_contract::BlobId;
use view::file_preview::Shows;
use view::prelude::*;
use view::wire::NodeKind;

use crate::{Files, words};

/// The video playing on the file's page, by its content.
pub(crate) struct Watching {
    pub(crate) content: BlobId,
    pub(crate) paused: bool,
}

impl Files {
    pub(crate) fn learn_hosted(&mut self, cx: &mut Context<Self>) {
        let hosted = cx.host().hosted();
        cx.spawn(async move |this, cx| {
            let hosted = hosted.await;
            let _ = this.update(cx, |view, cx| {
                view.host_draws_videos = hosted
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
        let pressed_again =
            (self.watching.as_ref()).is_some_and(|watching| watching.content == content);
        let paused = match &self.watching {
            Some(watching) if pressed_again => !watching.paused,
            _ => false,
        };
        let _ = (self.watch_refused).take_if(|(refused, _)| *refused == content);
        self.watching = Some(Watching { content, paused });
        cx.notify();
    }

    pub(crate) fn video_state(
        &mut self,
        content: BlobId,
        state: &MediaState,
        cx: &mut Context<Self>,
    ) {
        let refused = match &state.status {
            MediaStatus::Starting | MediaStatus::Live => return,
            MediaStatus::Gone => None,
            MediaStatus::Unsupported => Some(words::VIDEO_UNSUPPORTED.to_owned()),
            MediaStatus::Failed
            | MediaStatus::Denied
            | MediaStatus::Busy
            | MediaStatus::NoDevice => Some(match state.detail.is_empty() {
                true => words::VIDEO_FAILED.to_owned(),
                false => state.detail.clone(),
            }),
        };
        let watched_here =
            (self.watching.as_ref()).is_some_and(|watching| watching.content == content);
        if watched_here {
            self.watching = None;
        }
        if let Some(sentence) = refused {
            self.watch_refused = Some((content, sentence));
        }
        cx.notify();
    }
}
