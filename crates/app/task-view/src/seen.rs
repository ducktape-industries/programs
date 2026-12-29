//! The pictures of the question told, seen whole over all of Tasks: opened by a press on one, as they
//! were then, and closed by the reader or by whatever takes the view elsewhere.
use gallery_view::{Closed, Pictures, Up};
use view::prelude::*;

use crate::list::List;
use crate::read::Pictured;

impl List {
    pub(crate) fn learn_whether_the_app_reads_colours(&mut self, cx: &mut Context<Self>) {
        let hosted = cx.host().hosted();
        let learned = cx.hear(hosted, |list, hosted, _| {
            list.app_reads_colours = hosted.is_some_and(|hosted| hosted.has(FileShrink::KIND));
        });
        learned.detach();
    }

    pub(crate) fn see_picture(&mut self, pressed: usize, cx: &mut Context<Self>) {
        let shown = &self.yours.shown;
        let Some((question, pictures)) = shown.question.as_ref().zip(shown.pictures.ready()) else {
            return;
        };
        let (mut which, mut stills, mut selected) = (Vec::new(), Vec::new(), None);
        for (at, picture) in pictures.iter().enumerate() {
            let Pictured::Drawn(still) = picture else {
                continue;
            };
            if at == pressed {
                selected = Some(stills.len());
            }
            which.push(at as u64);
            stills.push(still.clone());
        }
        let Some(selected) = selected else {
            return;
        };
        let (from, reads_colours) = (question.names_its_pictures(), self.app_reads_colours);
        let seen = cx.new(|cx| Pictures::open((from, which), stills, selected, reads_colours, cx));
        cx.subscribe(&seen, |list, _, _: &Closed, cx| list.leave_pictures(cx))
            .detach();
        self.seen = Some(seen);
        cx.notify();
    }

    pub(crate) fn leave_pictures(&mut self, cx: &mut Context<Self>) {
        if self.seen.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn picture_up(&self) -> Option<Up> {
        self.seen.as_ref()?.get().up()
    }
}
