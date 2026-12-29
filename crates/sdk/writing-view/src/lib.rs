//! A field words are written in with their formatting, the one a message's composer and a letter share. The words are
//! markdown as a message has it (conversations-contract), so what is drawn while they are written is what is sent:
//! `preview` marks each formatted run and hides its markup while the caret is elsewhere, `formats` is what a press puts
//! round the selection, `signs` how the same press ends what it began, `items` and `code` what Enter goes on with, and
//! `cells` a sheet's cells as a table. The view keeps a [`Writing`] for each field, hands it the host's word
//! ([`Writing::changed`]) and sends the host the edits it answers; [`area`] is the field itself.

mod cells;
mod code;
mod drawn;
mod formats;
mod items;
mod preview;
mod signs;
#[cfg(test)]
mod tests;

use std::ops::{Deref, Range};

use serde::{Deserialize, Serialize};
use view::{ElementId, TextField, wire};

pub use code::Rewrite;
pub use drawn::{FormatButton, OnPress, area, claims, paste_claim, pressed};
pub use formats::Format;
pub use items::NextItem;

/// The words of one field, read as their field, and what the host draws of their formatting. It is kept as its field is.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Writing {
    field: TextField,
    /// The field as the host last told it, which the field itself has left once a change is heard.
    #[serde(skip)]
    told: Option<code::Told>,
    /// Whether the host draws code with lines of its own as one box.
    #[serde(skip)]
    boxes_code: bool,
    #[serde(skip)]
    restyled: u64,
}

impl Deref for Writing {
    type Target = TextField;

    fn deref(&self) -> &TextField {
        &self.field
    }
}

/// What a view draws of a writing beside the text the host shows: while it stays the same, a change needs no frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    selects: bool,
    writes_code: bool,
    formats: Vec<Format>,
    restyled: u64,
}

/// The host's word on a writing, taken; `finishes` is the edit that ends it as the writer meant, where his own hand
/// broke the edge of code. What the view asked for was finished before it was asked, and an undo stands as it reads.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Heard {
    pub finishes: Option<Rewrite>,
}

impl Writing {
    /// A new document: `text` and its atomic spans, the caret at its end.
    pub fn holds(&mut self, text: impl Into<String>, tokens: Vec<wire::TextToken>) {
        self.field.reset_with_tokens(text, tokens);
        self.stands();
    }

    /// The same document with this text in it and no field, for what is kept of several writings as one: it changes only
    /// as they do, where [`holds`](Self::holds) begins another document each time.
    pub fn saying(&self, text: String) -> Writing {
        let mut said = Writing {
            field: self.field.detached(),
            told: None,
            boxes_code: self.boxes_code,
            restyled: 0,
        };
        said.field.apply(&wire::TextChange {
            generation: said.field.generation(),
            revision: 0,
            edit: None,
            cursor: wire::TextRange::caret(text.len()),
            text,
            preedit: None,
            tokens: Vec::new(),
            marks: None,
            by: None,
        });
        said.stands();
        said
    }

    pub fn becomes(&mut self, other: &Writing) {
        (self.field).reset_with(other.text(), other.tokens(), other.marks());
        self.stands();
    }

    fn stands(&mut self) {
        self.told = Some(self.tells());
        self.restyle();
    }

    fn tells(&self) -> code::Told {
        code::Told::new(self.field.text(), self.field.selection())
    }

    /// What it is before the host says a word on it: as it stands.
    pub fn begins(&mut self, boxes_code: bool) {
        let told = self.tells();
        self.told.get_or_insert(told);
        self.boxes_code(boxes_code);
    }

    pub fn boxes_code(&mut self, boxes_code: bool) {
        if self.boxes_code != boxes_code {
            self.boxes_code = boxes_code;
            self.restyle();
        }
    }

    fn restyle(&mut self) {
        let look = preview::look(&self.field.text(), &self.field.tokens(), self.boxes_code);
        let carried = (look.marks == self.field.marks()) & (look.conceal == self.field.conceal());
        if carried {
            return;
        }
        self.field.set_marks(look.marks);
        self.field.set_conceal(look.conceal);
        self.restyled += 1;
    }

    /// The host's word on the field; nothing for one on a document it has since left.
    pub fn changed(&mut self, change: &wire::TextChange) -> Option<Heard> {
        if !self.field.apply(change) {
            return None;
        }
        self.restyle();
        let now = self.tells();
        let told = self.told.replace(now.clone()).unwrap_or_default();
        let is_settled = change.preedit.is_none() & now.selection.is_empty();
        if !is_settled {
            return Some(Heard::default());
        }
        let finishes = match change.by {
            Some(wire::ChangedBy::Hand) => code::finishes(&told, &now),
            Some(wire::ChangedBy::History | wire::ChangedBy::View) => None,
            None => code::closes(&told, &now),
        };
        Some(Heard { finishes })
    }

    pub fn drawn(&self) -> Drawn {
        Drawn {
            selects: self.selects(),
            writes_code: self.writes_code(),
            formats: self.formats(),
            restyled: self.restyled,
        }
    }

    pub fn selects(&self) -> bool {
        !self.field.selection().is_empty()
    }

    /// Whether the caret stands in code, or in the name of its language.
    pub fn writes_code(&self) -> bool {
        code::is_code(&self.field.text(), self.field.selection().start)
    }

    pub fn formats(&self) -> Vec<Format> {
        let (text, selection) = (self.field.text(), self.field.selection());
        let mut formats = preview::formats_at(&text, selection.clone());
        formats.extend(items::is_listed(&text, selection).then_some(Format::List));
        formats
    }

    /// What Enter makes of the selection in code; nothing where it is no code's Enter.
    pub fn enters_code(&self) -> Option<Rewrite> {
        code::enter(&self.field.text(), self.field.selection())
    }

    /// What Enter at the end of a list's line goes on with; nothing elsewhere.
    pub fn next_item(&self) -> Option<NextItem> {
        let selection = self.field.selection();
        let caret = selection.is_empty().then_some(selection.start)?;
        items::next_item(&self.field.text(), caret)
    }

    /// Where the words part for what comes to stand between them: at the selection, or behind the markup it stands
    /// within, which no cut would leave whole.
    pub fn parts_at(&self) -> Range<usize> {
        preview::parts_at(&self.field.text(), self.field.selection())
    }

    /// The ask that puts the caret of the host's field `editor` at this byte of the text.
    pub fn puts_caret(&self, editor: impl Into<ElementId>, at: usize) -> wire::WidgetCommand {
        self.asks(editor, Rewrite::caret(at))
    }

    /// The ask that has the host's field `editor` make `asked` of the text.
    pub fn asks(&self, editor: impl Into<ElementId>, asked: Rewrite) -> wire::WidgetCommand {
        let Rewrite {
            range,
            text,
            cursor,
        } = asked;
        self.field.replace(editor, range, text, None, cursor)
    }

    /// The pasted `text` over the selection: one edit, which the host undoes as one.
    pub fn paste(&self, editor: impl Into<ElementId>, text: &str) -> Option<wire::WidgetCommand> {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if text.is_empty() {
            return None;
        }
        let text = self.table_of(&text).unwrap_or(text);
        let put = code::puts_in(&self.field.text(), self.field.selection(), &text);
        Some(self.asks(editor, put))
    }

    // The table the cells of a sheet are written as, on lines of its own over the caret's. Code takes them as they are.
    fn table_of(&self, text: &str) -> Option<String> {
        if self.writes_code() {
            return None;
        }
        let table = cells::table(text)?;
        let written = self.field.text();
        let before = &written[..self.field.selection().start];
        let line = before.rsplit('\n').next().unwrap_or_default();
        let breaks = if line.trim().is_empty() { "" } else { "\n" };
        Some(format!("{breaks}{table}\n"))
    }

    /// The edits that put `format` round the selection, or take it away where the selection stands in it. At the edge
    /// of its words a caret goes past their signs, so that the press that began them ends them.
    pub fn press(&self, editor: impl Into<ElementId>, format: Format) -> Vec<wire::WidgetCommand> {
        formats::press(&self.field, &editor.into(), format)
    }
}

/// Where the lines `range` touches begin and end.
fn lines_of(text: &str, range: Range<usize>) -> Range<usize> {
    let start = text[..range.start].rfind('\n').map_or(0, |end| end + 1);
    let end = text[range.end..]
        .find('\n')
        .map_or(text.len(), |len| range.end + len);
    start..end
}

view::sentences!();
