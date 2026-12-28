//! A video file's screen: its first picture until a press plays it, a press again pauses or
//! resumes it, and its end or the host's refusal to play it closes it; a press on a refused video
//! plays it again.
use files_contract::BlobId;
use view::file_preview::Shows;
use view::prelude::*;
use view::wire::NodeKind;

use crate::Files;

struct Watching {
    content: BlobId,
    paused: bool,
}

/// The video of a file's page, each by its content: the one playing and the one the host refused.
#[derive(Default)]
pub(crate) struct Video {
    pub(crate) is_drawn_here: bool,
    watching: Option<Watching>,
    refused: Option<(BlobId, String)>,
}

impl Video {
    pub(crate) fn paused(&self, content: BlobId) -> Option<bool> {
        let watching = self.watching.as_ref()?;
        (watching.content == content).then_some(watching.paused)
    }

    pub(crate) fn refusal(&self, content: BlobId) -> Option<String> {
        let (refused, sentence) = self.refused.as_ref()?;
        (*refused == content).then(|| sentence.clone())
    }

    fn press(&mut self, content: BlobId) {
        let paused = self.paused(content).is_some_and(|paused| !paused);
        let _ = (self.refused).take_if(|(refused, _)| *refused == content);
        self.watching = Some(Watching { content, paused });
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

    pub(crate) fn video_state(
        &mut self,
        content: BlobId,
        state: &MediaState,
        cx: &mut Context<Self>,
    ) {
        let refused = match &state.status {
            MediaStatus::Starting | MediaStatus::Live => return,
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
