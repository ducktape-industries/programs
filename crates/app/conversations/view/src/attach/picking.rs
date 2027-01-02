//! What the attach button opens: a way to this device's files, and the files this conversation's
//! messages already have, each put on the draft by a press and taken off it by the next. The network
//! cannot list a sealed conversation's, so there the button opens this device's files itself.
use std::collections::BTreeSet;

use conversations_contract::AttachedIn;
use conversations_contract::message::Attachment;
use view::prelude::*;
use view::{Paged, Point, Reading, ScrollHandle};

use super::{Incoming, key_of};
use crate::composer::{Target, focus};
use crate::seals::Seal;
use crate::{Conversation, Pane, queries};

pub(crate) const DEVICE: &str = "chat-attach-device";

pub(crate) struct Picking {
    pub(crate) target: Target,
    pub(crate) at: (f32, f32),
    pub(crate) kept: Paged<AttachedIn, Conversation>,
    pub(crate) cursor: (usize, usize),
    pub(crate) scroll: ScrollHandle,
}

/// How `count` files stand in lines of `across`.
#[derive(Clone, Copy)]
pub(crate) struct Lines {
    pub(crate) count: usize,
    pub(crate) across: usize,
}

impl Lines {
    pub(crate) fn len(self) -> usize {
        self.count.div_ceil(self.across)
    }

    pub(crate) fn last(self, line: usize) -> usize {
        let from = line * self.across;
        (self.count.saturating_sub(from))
            .clamp(1, self.across)
            .saturating_sub(1)
    }

    pub(crate) fn stands(self, (line, cell): (usize, usize)) -> (usize, usize) {
        let line = line.min(self.len().saturating_sub(1));
        (line, cell.min(self.last(line)))
    }
}

impl Picking {
    pub(crate) fn moves_to(&mut self, line: usize, tall: Pixels) {
        self.cursor.0 = line;
        self.scroll.set_offset(Point {
            x: px(0.),
            y: tall * -(line.saturating_sub(1) as f32),
        });
    }

    /// Each content once, as the newest message that has it names it.
    pub(crate) fn contents(&self) -> Vec<&AttachedIn> {
        let mut told = BTreeSet::new();
        let rows = self.kept.rows().iter();
        rows.filter(|kept| told.insert(&kept.chunks)).collect()
    }
}

impl Conversation {
    pub(crate) fn open_picking(
        &mut self,
        target: Target,
        at: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.seal_wanted(target.channel(), cx) == Seal::Sealed {
            return match self.no_files_sealed() {
                Some(why) => self.say(&target, why),
                None => self.pick_files(target, cx),
            };
        }
        let resource = crate::place::resource(target.channel());
        let read = move |reading: &Reading, after| {
            queries::attached_in(reading.host(), resource.clone(), after)
        };
        let kept = Paged::new(read, |chat| Some(&mut chat.picking.as_mut()?.kept), cx);
        self.picking = Some(Picking {
            target,
            at,
            kept,
            cursor: (0, 0),
            scroll: ScrollHandle::new(),
        });
        window.focus(DEVICE);
    }

    /// Closes it, and answers whose draft it was over. Under a finger the keyboard stays down.
    pub(crate) fn close_picking(&mut self, window: &mut Window) -> Option<Target> {
        let target = self.picking.take()?.target;
        if !window.touch() {
            focus(window, &target.key());
        }
        Some(target)
    }

    pub(crate) fn pick_from_the_device(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(target) = self.close_picking(window) {
            self.pick_files(target, cx);
        }
    }

    pub(crate) fn more_to_attach(&mut self, cx: &mut Context<Self>) {
        if let Some(picking) = &mut self.picking {
            picking.kept.more(cx);
        }
    }

    pub(crate) fn toggle_kept(&mut self, file: &Attachment, cx: &mut Context<Self>) {
        let Some(target) = self.picking.as_ref().map(|picking| picking.target.clone()) else {
            return;
        };
        let is_known = self.files().kept(file).is_some();
        if !is_known {
            return;
        }
        match self.on_the_draft(&target, file) {
            Some(id) => self.remove_file(&target, id, cx),
            None => self.attach_again(&target, std::slice::from_ref(file), cx),
        }
    }

    /// The file of `target`'s draft that has the bytes `file` has.
    pub(crate) fn on_the_draft(&self, target: &Target, file: &Attachment) -> Option<u64> {
        let files = self.files();
        let chunks = files.chunks(file)?;
        let draft = self.drafts.get(&target.key())?;
        let unsent = draft.attachments.iter().filter(|file| !file.sent);
        let mut has_them = unsent.filter(|file| {
            let read = file.read_as().and_then(|read| files.chunks(read));
            read.as_ref() == Some(&chunks)
        });
        has_them.next().map(|file| file.id)
    }

    /// What `Attach again` in a message's menu takes: the picture pressed, or every file of the
    /// message, once their bytes are known. One sent before the conversation was sealed is none: its
    /// bytes lie open.
    pub(crate) fn files_to_attach(&self, pane: Pane, seq: u64) -> Vec<Attachment> {
        if !self.may_write() {
            return Vec::new();
        }
        let files = self.files();
        let mut known = self.kept_files(pane, seq);
        let is_sealed = self.sealed(&self.room_id());
        known.retain(|file| {
            let kept = files.kept(file);
            kept.is_some_and(|kept| kept.sealed.is_some() == is_sealed)
        });
        let Some(pressed) = self.menu_picture() else {
            return known;
        };
        let pressed = known.into_iter().find(|file| key_of(file) == *pressed);
        pressed.into_iter().collect()
    }

    pub(crate) fn attach_from(
        &mut self,
        pane: Pane,
        seq: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let files = self.files_to_attach(pane, seq);
        let target = Target::Post {
            channel: self.room_id(),
            thread: pane.root(),
        };
        self.close_menu();
        focus(window, &target.key());
        self.attach_again(&target, &files, cx);
        cx.notify();
    }

    fn attach_again(&mut self, target: &Target, files: &[Attachment], cx: &mut Context<Self>) {
        let held = self.files();
        let kept = files.iter().filter_map(|file| held.kept(file));
        let kept = kept.map(Incoming::Kept).collect();
        drop(held);
        self.take_in(target, kept, cx);
    }
}
