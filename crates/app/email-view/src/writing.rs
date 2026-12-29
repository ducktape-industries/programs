//! What a hand does in the box a letter is written in: its words and its keys, the formats, and the
//! files put in it. Each acts on the letter of the route.
use email_contract::{File, file_fits, file_weighs};
use file_reads::picked::only_names;
use view::methods::{ClipboardFiles, FilePick, FileRelease, Pasted, Pick, Picked};
use view::prelude::*;
use view::unsent::Records;
use view::wire::keyboard::{Key, KeyState, Named};
use view::wire::{Edge, KeyClaim, TextChange};
use view::{Modifiers, Shortcut};
use writing_view::Format;

use crate::body::{Body, Caret, Side};
use crate::draft::{self, Coming, Draft};
use crate::{Email, words};

pub(crate) const SEND: Shortcut =
    Shortcut::new("email/send", crate::sentences::send, &["secondary-enter"]).while_typing();
/// The formats a letter is written with, in the order of their controls.
pub(crate) const FORMATS: [Format; 7] = [
    Format::Bold,
    Format::Italic,
    Format::Link,
    Format::List,
    Format::Quote,
    Format::Code,
    Format::CodeBlock,
];

/// Where files put in a letter go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Put {
    /// A picture stands where the caret is, and any other file hangs under the words.
    InTheWords,
    UnderThem,
}

fn bare(key: Named) -> KeyClaim {
    KeyClaim {
        key: Key::Named(key),
        modifiers: Modifiers::default(),
        command: false,
    }
}

/// The keys a field of the letter gives up: some wherever its caret is, and some at an edge a picture
/// stands at.
pub(crate) fn claims(body: &Body, field: u32, cx: &App) -> (Vec<KeyClaim>, Vec<(Edge, KeyClaim)>) {
    let mut anywhere = SEND.claims(cx);
    anywhere.extend(writing_view::claims(&FORMATS, cx));
    anywhere.push(writing_view::paste_claim());
    if body.enters(field) {
        anywhere.push(bare(Named::Enter));
    }
    let before = [
        (Edge::Start, bare(Named::Backspace)),
        (Edge::Start, bare(Named::ArrowLeft)),
        (Edge::FirstRow, bare(Named::ArrowUp)),
    ];
    let after = [
        (Edge::End, bare(Named::Delete)),
        (Edge::End, bare(Named::ArrowRight)),
        (Edge::LastRow, bare(Named::ArrowDown)),
    ];
    let mut edges = Vec::new();
    for (side, keys) in [(Side::Before, before), (Side::After, after)] {
        if body.beside(field, side).is_some() {
            edges.extend(keys);
        }
    }
    (anywhere, edges)
}

fn release(files: &[Picked], cx: &Context<Email>) {
    let handles: Vec<u64> = files.iter().map(|picked| picked.file).collect();
    if !handles.is_empty() {
        cx.host().notify::<FileRelease>(handles);
    }
}

impl Email {
    fn writes(&mut self) -> Option<&mut Draft> {
        let draft = self.drafts.get_mut(&self.route.letter())?;
        draft.out.is_none().then_some(draft)
    }

    pub(crate) fn letter_is_drawn(&mut self) {
        let boxes_code = self.boxes_code;
        if let Some(draft) = self.drafts.get_mut(&self.route.letter()) {
            draft.is_drawn(boxes_code);
        }
    }

    /// The host's word on a field of the letter, which draws a frame only where more than its text
    /// moved.
    pub(crate) fn letter_hears(
        &mut self,
        field: u32,
        change: &TextChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = self.writes() else {
            return;
        };
        if let Some(finishes) = draft.text.hears(field, change) {
            window.dispatch(finishes);
        }
        if draft.stands_as_drawn() {
            Records::settle(self, cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn caret_comes_to(&mut self, field: u32, cx: &mut Context<Self>) {
        let Some(draft) = self.writes() else {
            return;
        };
        draft.text.comes_to(field);
        if !draft.stands_as_drawn() {
            cx.notify();
        }
    }

    /// A key a field of the letter gave up ([`claims`]).
    pub(crate) fn letter_keyed(
        &mut self,
        field: u32,
        key: &KeyState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.caret_comes_to(field, cx);
        if SEND.is_claimed(key, cx) {
            return self.send(cx);
        }
        if let Some(format) = writing_view::pressed(&FORMATS, key, cx) {
            return self.format(format, window, cx);
        }
        match &key.key {
            Key::Character(_) => self.paste(cx),
            Key::Named(Named::Enter) => {
                let made = self.writes().and_then(|draft| draft.text.makes_of_enter());
                if let Some(made) = made {
                    window.dispatch(made);
                }
            }
            Key::Named(Named::Backspace) => self.leaves_out_beside(field, Side::Before, window, cx),
            Key::Named(Named::Delete) => self.leaves_out_beside(field, Side::After, window, cx),
            Key::Named(Named::ArrowUp | Named::ArrowLeft) => {
                self.goes_past(field, Side::Before, window, cx)
            }
            Key::Named(Named::ArrowDown | Named::ArrowRight) => {
                self.goes_past(field, Side::After, window, cx)
            }
            _ => {}
        }
    }

    pub(crate) fn format(&mut self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.writes() else {
            return;
        };
        window.focus(draft.text.at().id());
        for edit in draft.text.presses(format) {
            window.dispatch(edit);
        }
        cx.notify();
    }

    pub(crate) fn turn_formats(&mut self, cx: &mut Context<Self>) {
        if let Some(draft) = self.writes() {
            draft.shows_formats = !draft.shows_formats;
        }
        cx.notify();
    }

    fn caret_goes(&mut self, to: Option<Caret>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((draft, caret)) = self.writes().zip(to) else {
            return;
        };
        draft.text.comes_to(caret.field);
        window.focus(draft.text.at().id());
        if let Some(asked) = draft.text.puts(caret) {
            window.dispatch(asked);
        }
        cx.notify();
    }

    fn goes_past(&mut self, field: u32, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let past = (self.writes()).and_then(|draft| draft.text.past(field, side));
        self.caret_goes(past, window, cx);
    }

    fn leaves_out_beside(
        &mut self,
        field: u32,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let picture = (self.writes()).and_then(|draft| draft.text.beside(field, side));
        if let Some(picture) = picture {
            self.leave_picture_out(picture, window, cx);
        }
    }

    pub(crate) fn leave_picture_out(
        &mut self,
        place: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let caret = (self.writes()).and_then(|draft| draft.text.leaves_out(place));
        self.caret_goes(caret, window, cx);
    }

    pub(crate) fn leave_file_out(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(draft) = self.writes().filter(|draft| at < draft.files.len()) {
            draft.files.remove(at);
        }
        cx.notify();
    }

    pub(crate) fn leave_missing_out(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(draft) = self.writes().filter(|draft| at < draft.missing.len()) {
            draft.missing.remove(at);
        }
        cx.notify();
    }

    pub(crate) fn pick_files(&mut self, put: Put, cx: &mut Context<Self>) {
        let (host, letter) = (cx.host(), self.route.letter());
        let Some(draft) = self.writes().filter(|draft| draft.picking.is_none()) else {
            return;
        };
        draft.refused = None;
        let picked = host.ask::<FilePick>(Pick { multiple: true });
        draft.picking = Some(cx.hear(picked, move |view, picked, cx| {
            if let Some(draft) = view.drafts.get_mut(&letter) {
                draft.picking = None;
            }
            view.given(&letter, picked, put, cx);
        }));
        cx.notify();
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let letter = self.route.letter();
        let pasted = cx.host().ask::<ClipboardFiles>(());
        cx.spawn(async move |this, cx| {
            let pasted = pasted.await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.pasted(&letter, pasted, window, cx);
            });
        })
        .detach();
    }

    /// Words win over a picture of them that came along, but for those that only name the files.
    fn pasted(
        &mut self,
        letter: &str,
        pasted: Result<Pasted, Error>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Pasted { files, text } = match pasted {
            Ok(pasted) => pasted,
            Err(refusal) => return self.given(letter, Err(refusal), Put::InTheWords, cx),
        };
        let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
        let is_files = !names.is_empty() && only_names(&text, &names);
        if is_files {
            return self.given(letter, Ok(files), Put::InTheWords, cx);
        }
        release(&files, cx);
        if self.route.letter() != letter {
            return;
        }
        if let Some(edit) = self.writes().and_then(|draft| draft.text.pastes(&text)) {
            window.dispatch(edit);
        }
    }

    pub(crate) fn dropped(&mut self, files: Vec<Picked>, cx: &mut Context<Self>) {
        let letter = self.route.letter();
        self.given(&letter, Ok(files), Put::InTheWords, cx);
    }

    /// Reads files given to a letter, as far as it has room for them.
    fn given(
        &mut self,
        letter: &str,
        given: Result<Vec<Picked>, Error>,
        put: Put,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let draft = self.drafts.get_mut(letter);
        let draft = draft.filter(|draft| draft.out.is_none());
        let picked = match (draft, given) {
            (Some(draft), Err(refusal)) => {
                draft.refused = Some(design::sentence(&refusal));
                return;
            }
            (None, Err(_)) => return,
            (None, Ok(picked)) => return release(&picked, cx),
            (Some(draft), Ok(picked)) => {
                draft.refused = None;
                let weights = picked.iter().map(|picked| file_weighs(picked.size));
                let (weight, room) = (weights.fold(0, u64::saturating_add), draft.room());
                if weight > room {
                    draft.refused = Some(words::too_large(file_fits(room)));
                    return release(&picked, cx);
                }
                picked
            }
        };
        let Some(first) = picked.first().map(|picked| picked.file) else {
            return;
        };
        let weights = picked.iter().map(|picked| file_weighs(picked.size));
        let weight = weights.sum();
        let reading = self.reads_files(letter.to_owned(), (first, picked), put, cx);
        if let Some(draft) = self.drafts.get_mut(letter) {
            draft.coming.insert(first, Coming { weight, reading });
        }
    }

    fn reads_files(
        &self,
        letter: String,
        (first, picked): (u64, Vec<Picked>),
        put: Put,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let host = cx.host();
        cx.spawn(async move |this, cx| {
            let handles = picked.iter().map(|picked| picked.file).collect();
            let read = draft::files(&host, picked).await;
            host.notify::<FileRelease>(handles);
            let _ = this.update_in(cx, |view, window, cx| {
                view.takes_in(&letter, (first, read), put, window, cx);
            });
        })
    }

    fn takes_in(
        &mut self,
        letter: &str,
        (first, read): (u64, Result<Vec<File>, Error>),
        put: Put,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let is_open = self.route.letter() == letter;
        let Some(draft) = self.drafts.get_mut(letter) else {
            return;
        };
        draft.coming.remove(&first);
        let files = match read {
            Ok(files) => files,
            Err(refusal) => {
                draft.refused = Some(design::sentence(&refusal));
                return;
            }
        };
        draft.holds(&files);
        let (caret, others) = match put {
            Put::InTheWords => draft.text.takes_in(files),
            Put::UnderThem => (None, files),
        };
        draft.files.extend(others);
        if is_open {
            self.caret_goes(caret, window, cx);
        }
    }
}
