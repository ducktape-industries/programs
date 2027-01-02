//! What a person drew or typed that the network has not answered, by the board and account it is
//! for: it outlives the board being shown and the view's instance.
use crate::{
    BoardRead, Editor, Elsewhere, Label, Panel, Place, Sketches, Typing,
    agent::Question,
    pending::{Basis, Draft, Paper},
    scene::Selection,
};
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use view::prelude::*;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    #[serde(with = "view::borsh_bytes")]
    boards: Vec<Unsent>,
    elsewhere: Option<Elsewhere>,
}

#[derive(Default, BorshSerialize, BorshDeserialize)]
pub(crate) struct Unsent {
    pub(crate) place: Place,
    drafts: Vec<Draft>,
    allocated: u64,
    rejected: Vec<(Draft, String)>,
    typed: Option<(Label, u64, String)>,
    asked: Asked,
    inline_edit: bool,
}

/// A question to an agent, written or on its way.
#[derive(Default, BorshSerialize, BorshDeserialize)]
struct Asked {
    note: String,
    agent: Option<u64>,
    subject: String,
    selected: Selection,
    basis: Basis,
    queued: bool,
    sent: Option<question_view::Question>,
}

impl Question {
    pub fn unsent(&self) -> bool {
        !self.note.text().trim().is_empty() || self.asking.question().is_some()
    }
}

impl Editor {
    /// The words being typed, once anything of them is the person's own.
    fn typed(&self) -> Option<&Typing> {
        self.panel.typing().filter(|typing| typing.is_changed())
    }
    fn unsent(&self) -> bool {
        !self.paper.pending.is_empty()
            || !self.rejected.is_empty()
            || self.typed().is_some()
            || self.question.unsent()
    }
    pub(crate) fn kept(&self) -> Option<Unsent> {
        let place = self.place.filter(|_| self.unsent())?;
        let q = &self.question;
        Some(Unsent {
            place,
            drafts: self.paper.pending.clone(),
            allocated: self.paper.allocated(),
            rejected: self.rejected.clone(),
            typed: (self.typed()).map(|typing| (typing.label, typing.since, typing.words.text())),
            asked: Asked {
                note: q.note.text().to_owned(),
                agent: q.chosen,
                subject: q.subject.clone(),
                selected: q.selected.clone(),
                basis: q.basis.clone(),
                queued: q.queued,
                sent: q.asking.question().cloned(),
            },
            inline_edit: self.inline_edit,
        })
    }
}

impl From<Unsent> for Editor {
    fn from(kept: Unsent) -> Self {
        let mut e = Editor {
            place: Some(kept.place),
            paper: Paper::again(kept.drafts, kept.allocated),
            rejected: kept.rejected,
            inline_edit: kept.inline_edit,
            question: Question {
                chosen: kept.asked.agent,
                subject: kept.asked.subject,
                selected: kept.asked.selected,
                basis: kept.asked.basis,
                queued: kept.asked.queued,
                asking: kept.asked.sent.into(),
                ..Question::default()
            },
            ..Editor::default()
        };
        e.question.note.reset(&kept.asked.note);
        if let Some((label, since, text)) = kept.typed {
            let words = TextField::new(text);
            e.panel = Panel::Text(Typing {
                label,
                since,
                was: None,
                words,
                high: None,
            });
        }
        e
    }
}

impl Sketches {
    pub(crate) fn editors(&self) -> impl Iterator<Item = &Editor> {
        std::iter::once(&self.editor).chain(self.left.values())
    }
    /// The editor of `place`, shown or not.
    pub(crate) fn at(&mut self, place: Place) -> Option<&mut Editor> {
        if self.editor.place == Some(place) {
            Some(&mut self.editor)
        } else {
            self.left.get_mut(&place)
        }
    }
    pub fn seated(&self, place: Place) -> bool {
        self.session.account == Some(place.0)
    }
    /// Puts the shown editor by while anything in it is unsent.
    pub fn put_by(&mut self, cx: &mut Context<Self>) {
        self.finish_text(cx);
        let mut e = std::mem::take(&mut self.editor);
        let Some(place) = e.place else {
            return;
        };
        e.cancel();
        e.jump = None;
        e.notice = None;
        if e.board.failed().is_some() {
            e.board = BoardRead::Rests;
        }
        if e.panel.typing().is_none() {
            e.panel = Panel::None;
        }
        if e.unsent() {
            self.left.insert(place, e);
        }
    }
    pub(crate) fn take_up(&mut self, place: Place) -> Editor {
        self.elsewhere.take_if(|(of, _)| *of == Some(place));
        let left = self.left.remove(&place);
        left.unwrap_or_else(|| Editor {
            place: Some(place),
            ..Editor::default()
        })
    }
    /// Drops an editor put by once nothing in it is unsent.
    pub fn let_go(&mut self, place: Place) {
        if self.left.get(&place).is_some_and(|e| !e.unsent()) {
            self.left.remove(&place);
        }
    }
    /// The seated account's boards put by.
    pub fn left_here(&self) -> Vec<Place> {
        let places = self.left.keys().copied();
        places.filter(|place| self.seated(*place)).collect()
    }
    /// Says what a board that is not shown was refused, on whatever is shown.
    pub fn say_elsewhere(&mut self, place: Place, why: &str) {
        if self.editor.place == Some(place) {
            return;
        }
        let left = self.left.get(&place).and_then(|e| e.head.as_ref());
        let name = left.map_or(say!(sketch_place, place = place.1), |h| {
            crate::title(&h.board)
        });
        let said = say!(name_has_change_that_wasnt, name, why);
        self.elsewhere = Some((Some(place), said));
    }
}

impl Serialize for Sketches {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let unrecorded = self.editors().filter(|e| !e.is_recorded);
        Kept {
            boards: unrecorded.filter_map(Editor::kept).collect(),
            elsewhere: self.elsewhere.clone(),
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for Sketches {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let kept = Kept::deserialize(d)?;
        let left = kept.boards.into_iter().map(|b| (b.place, Editor::from(b)));
        Ok(Self {
            left: left.collect(),
            elsewhere: kept.elsewhere,
            ..Self::default()
        })
    }
}
