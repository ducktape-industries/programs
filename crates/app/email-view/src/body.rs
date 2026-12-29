//! What a letter says while it is written: fields of words with its pictures between them, so the caret
//! has a place before and after each. A field keeps its number and its undo as long as its words stay
//! whole; where a picture parts them, or goes and leaves them one text, a new one begins.
use conversations_contract::document::typed;
use email_contract::File;
use email_sealed::{Part, Says, formatted};
use mail::page::Piece;
use mail::reading::{Read, is_a_picture};
use prose::Block;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use view::prelude::*;
use view::wire;
use writing_view::{Drawn, Format, Rewrite, Writing};

use crate::opens::Picture;

/// How many words of a letter a list of mails has room for at most.
const FIRST_WORDS: usize = 30;

#[derive(Default)]
pub(crate) struct Field {
    number: u32,
    pub(crate) words: Writing,
}

impl Field {
    pub(crate) fn number(&self) -> u32 {
        self.number
    }

    pub(crate) fn id(&self) -> ElementId {
        ElementId::Name(match self.number {
            0 => "email-text".into(),
            number => format!("email-text-{number}").into(),
        })
    }

    /// What Enter makes here where it is more than a new line: the end of code, a list's next item.
    fn enters(&self) -> Option<Rewrite> {
        let in_code = self.words.enters_code();
        in_code.or_else(|| self.words.next_item().map(|item| item.asks))
    }
}

/// A picture that stands between two fields.
pub(crate) struct Standing {
    pub(crate) file: File,
    /// What it shows, in words.
    pub(crate) words: String,
    pub(crate) picture: Picture,
}

impl Standing {
    /// The file as a picture, or itself where nobody would see one.
    fn of(file: File, words: &str) -> Result<Standing, File> {
        let picture = Picture::of(&file.bytes).filter(|_| is_a_picture(file.kind()));
        match picture {
            Some(picture) => Ok(Standing {
                words: words.to_owned(),
                picture,
                file,
            }),
            None => Err(file),
        }
    }
}

/// Where the caret goes: a field, and the byte of its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Caret {
    pub(crate) field: u32,
    pub(crate) at: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Before,
    After,
}

/// What is drawn of the words beside what the host shows by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    fields: Vec<(Drawn, bool)>,
    /// The field whose formats its controls show.
    caret_in: u32,
    is_blank: bool,
}

#[derive(Default)]
pub(crate) struct Body {
    first: Field,
    under: Vec<(Standing, Field)>,
    /// The field the caret was in last.
    caret_in: u32,
    /// The highest number a field was given.
    newest: u32,
    /// The document its words are kept as while pictures part them. No field shows it, so one that comes
    /// back with it is none the host takes for what it has.
    whole: Writing,
}

fn writing(words: &str) -> Writing {
    let mut writing = Writing::default();
    writing.holds(words, Vec::new());
    writing
}

/// Its words alone are kept, as one field: its pictures go as the files of a letter do.
impl Serialize for Body {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.under.is_empty() {
            true => self.first.words.serialize(serializer),
            false => {
                let words = self.fields().map(|field| field.words.text());
                let words: Vec<String> = words.filter(|words| !words.trim().is_empty()).collect();
                self.whole.saying(words.join("\n\n")).serialize(serializer)
            }
        }
    }
}

impl<'de> Deserialize<'de> for Body {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Body, D::Error> {
        let words = Writing::deserialize(deserializer)?;
        Ok(Body {
            first: Field { number: 0, words },
            ..Body::default()
        })
    }
}

impl Body {
    pub(crate) fn over(read: &Read) -> Body {
        let mut body = Body::default();
        let mut said: Vec<Block> = Vec::new();
        for piece in read.page.own.iter().chain(&read.page.quoted) {
            let (id, words) = match piece {
                Piece::Said(block) => {
                    said.push(block.clone());
                    continue;
                }
                Piece::Picture { id, words } => (id, words),
            };
            let carried = read.pictures.iter().find(|picture| picture.id == *id);
            let standing = carried.map(|picture| Standing::of(picture.file.clone(), words));
            if let Some(Ok(standing)) = standing {
                body.last().words.holds(typed(&said), Vec::new());
                said.clear();
                let field = body.new_field();
                body.under.push((standing, field));
            }
        }
        body.last().words.holds(typed(&said), Vec::new());
        body
    }

    fn new_field(&mut self) -> Field {
        self.newest += 1;
        Field {
            number: self.newest,
            words: Writing::default(),
        }
    }

    fn last(&mut self) -> &mut Field {
        match self.under.last_mut() {
            Some((_, field)) => field,
            None => &mut self.first,
        }
    }

    pub(crate) fn first(&self) -> &Field {
        &self.first
    }

    pub(crate) fn under(&self) -> &[(Standing, Field)] {
        &self.under
    }

    fn fields(&self) -> impl Iterator<Item = &Field> {
        std::iter::once(&self.first).chain(self.under.iter().map(|(_, field)| field))
    }

    fn fields_mut(&mut self) -> impl Iterator<Item = &mut Field> {
        let under = self.under.iter_mut().map(|(_, field)| field);
        std::iter::once(&mut self.first).chain(under)
    }

    fn numbered(&self, number: u32) -> Option<&Field> {
        self.fields().find(|field| field.number == number)
    }

    pub(crate) fn at(&self) -> &Field {
        self.numbered(self.caret_in).unwrap_or(&self.first)
    }

    pub(crate) fn comes_to(&mut self, field: u32) {
        self.caret_in = field;
    }

    pub(crate) fn begins(&mut self, boxes_code: bool) {
        self.fields_mut()
            .for_each(|field| field.words.begins(boxes_code));
    }

    pub(crate) fn has_pictures(&self) -> bool {
        !self.under.is_empty()
    }

    pub(crate) fn is_blank(&self) -> bool {
        !self.has_pictures() & self.first.words.is_blank()
    }

    /// What it begins with, as a list of mails says it.
    pub(crate) fn first_words(&self) -> String {
        let written = self.fields().map(|field| field.words.text().to_owned());
        let written = written.collect::<Vec<_>>().join(" ");
        let words = written.split_whitespace().take(FIRST_WORDS);
        words.collect::<Vec<_>>().join(" ")
    }

    pub(crate) fn shown(&self) -> Shown {
        let fields = self.fields();
        let fields = fields.map(|field| (field.words.drawn(), field.enters().is_some()));
        Shown {
            fields: fields.collect(),
            caret_in: self.at().number,
            is_blank: self.is_blank(),
        }
    }

    pub(crate) fn enters(&self, field: u32) -> bool {
        self.numbered(field).and_then(Field::enters).is_some()
    }

    /// The host's word on a field, and the edit that ends it as its writer meant.
    pub(crate) fn hears(
        &mut self,
        field: u32,
        change: &wire::TextChange,
    ) -> Option<wire::WidgetCommand> {
        self.caret_in = field;
        let field = self.fields_mut().find(|it| it.number == field)?;
        let finishes = field.words.changed(change)?.finishes?;
        Some(field.words.asks(field.id(), finishes))
    }

    pub(crate) fn presses(&self, format: Format) -> Vec<wire::WidgetCommand> {
        let field = self.at();
        field.words.press(field.id(), format)
    }

    pub(crate) fn pastes(&self, text: &str) -> Option<wire::WidgetCommand> {
        let field = self.at();
        field.words.paste(field.id(), text)
    }

    pub(crate) fn makes_of_enter(&self) -> Option<wire::WidgetCommand> {
        let field = self.at();
        Some(field.words.asks(field.id(), field.enters()?))
    }

    pub(crate) fn puts(&self, caret: Caret) -> Option<wire::WidgetCommand> {
        let field = self.numbered(caret.field)?;
        Some(field.words.puts_caret(field.id(), caret.at))
    }

    /// Puts these files where the caret is, the pictures between the words there. What is none is given
    /// back, to hang under the letter.
    pub(crate) fn takes_in(&mut self, files: Vec<File>) -> (Option<Caret>, Vec<File>) {
        let mut pictures = Vec::new();
        let mut others = Vec::new();
        for file in files {
            let words = file.name.clone();
            match Standing::of(file, &words) {
                Ok(standing) => pictures.push(standing),
                Err(file) => others.push(file),
            }
        }
        let caret = (!pictures.is_empty()).then(|| self.stands(pictures));
        (caret, others)
    }

    fn stands(&mut self, pictures: Vec<Standing>) -> Caret {
        let number = self.at().number;
        let place = self.fields().position(|field| field.number == number);
        let place = place.unwrap_or_default();
        let mut fields = vec![self.after(place)];
        while fields.len() < pictures.len() {
            let between = self.new_field();
            fields.insert(0, between);
        }
        let last = fields.last().map_or(number, Field::number);
        let put = pictures.into_iter().zip(fields);
        self.under.splice(place..place, put);
        self.whole = Writing::default();
        self.caret_in = last;
        Caret { field: last, at: 0 }
    }

    /// Parts the field at this place where its caret is, and gives the one with the words after it.
    fn after(&mut self, place: usize) -> Field {
        let new = self.new_field();
        let Some(field) = self.fields_mut().nth(place) else {
            return new;
        };
        let (parts, words) = (field.words.parts_at(), field.words.text());
        let (before, after) = (&words[..parts.start], &words[parts.end..]);
        let takes_words_away = !parts.is_empty();
        if after.trim().is_empty() & !takes_words_away {
            return new;
        }
        if before.trim().is_empty() & !takes_words_away {
            return std::mem::replace(field, new);
        }
        field.words.holds(before.trim_end(), Vec::new());
        Field {
            number: new.number,
            words: writing(after.trim_start_matches('\n')),
        }
    }

    /// Takes the picture at this place out, and makes one text of the words around it.
    pub(crate) fn leaves_out(&mut self, place: usize) -> Option<Caret> {
        if place >= self.under.len() {
            return None;
        }
        let (_, after) = self.under.remove(place);
        let before = self.fields_mut().nth(place)?;
        let (words, more) = (before.words.text(), after.words.text());
        let at = match (words.trim().is_empty(), more.trim().is_empty()) {
            (_, true) => words.len(),
            (true, false) => {
                *before = after;
                0
            }
            (false, false) => {
                let words = words.trim_end();
                before.words.holds(format!("{words}\n{more}"), Vec::new());
                words.len() + 1
            }
        };
        let field = before.number;
        self.caret_in = field;
        Some(Caret { field, at })
    }

    /// The place of the picture on this side of the field the caret is in.
    pub(crate) fn beside(&self, field: u32, side: Side) -> Option<usize> {
        let place = self.fields().position(|it| it.number == field)?;
        let picture = match side {
            Side::Before => place.checked_sub(1)?,
            Side::After => place,
        };
        (picture < self.under.len()).then_some(picture)
    }

    /// Where the caret comes out past the picture on this side of a field.
    pub(crate) fn past(&self, field: u32, side: Side) -> Option<Caret> {
        let picture = self.beside(field, side)?;
        let (place, at_its_end) = match side {
            Side::Before => (picture, true),
            Side::After => (picture + 1, false),
        };
        let field = self.fields().nth(place)?;
        let at = if at_its_end {
            field.words.text().len()
        } else {
            0
        };
        let field = field.number;
        Some(Caret { field, at })
    }

    /// What the letter says, over its pictures and then the files that hang under it.
    fn says(&self, files: Vec<File>) -> Says {
        let words: Vec<String> = self.fields().map(|field| field.words.text()).collect();
        let pictures = self.under.iter().enumerate();
        let pictures = pictures.map(|(at, (standing, _))| Part::Picture(at, &standing.words));
        let mut pictures = pictures.collect::<Vec<_>>().into_iter();
        let mut parts = Vec::with_capacity(words.len() * 2);
        for words in &words {
            parts.push(Part::Words(words));
            parts.extend(pictures.next());
        }
        formatted(&parts, files)
    }

    pub(crate) fn goes_with(&self, attached: &[File]) -> Says {
        let pictures = self.under.iter().map(|(standing, _)| &standing.file);
        self.says(pictures.chain(attached).cloned().collect())
    }

    /// The bytes it takes of a mail, its pictures among them.
    pub(crate) fn weight(&self) -> u64 {
        let Says { text, files } = self.says(Vec::new());
        let pictures = self.under.iter().map(|(standing, _)| &standing.file);
        email_contract::letter_weighs(&text, files.iter().chain(pictures))
    }
}

#[cfg(test)]
#[path = "tests/body.rs"]
mod tests;
