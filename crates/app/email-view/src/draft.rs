//! A letter as it is written, before anything of it leaves this device: an answer under its thread,
//! or a new letter with whom it goes to.
use std::collections::BTreeMap;

use email_contract::{File, LARGEST, Letter, MailboxId, Op, Person, ThreadId, file_fits};
use email_sealed::{Says, people, written};
use mail::reading::Read;
use view::file_preview::content_type;
use view::methods::{FileRead, Picked, ReadFile};
use view::prelude::*;

use crate::body::{self, Body};
use crate::letters::Written;
use crate::words;

#[derive(Default)]
pub(crate) struct Draft {
    /// The address it goes out from.
    pub(crate) from: Option<MailboxId>,
    pub(crate) to: TextField,
    pub(crate) subject: TextField,
    pub(crate) text: Body,
    /// The thread it goes in, for one written over a letter that did not go out.
    pub(crate) thread: Option<ThreadId>,
    /// The Message-IDs of that thread before it, oldest first.
    refers: Vec<String>,
    /// The others on the mail it answers whom its reader has it go to as well.
    also: Vec<String>,
    /// What hangs under its words.
    pub(crate) files: Vec<File>,
    /// The files it was written with and has no more, since its record holds their names alone.
    pub(crate) missing: Vec<String>,
    pub(crate) refused: Option<String>,
    /// The files its writer is asked for on this device.
    pub(crate) picking: Option<Task<()>>,
    /// Files on their way into it, by the first of them, which it waits for.
    pub(crate) coming: BTreeMap<u64, Coming>,
    pub(crate) out: Option<Task<()>>,
    /// The letter sent last and its op, while nobody knows whether a block took it.
    pub(crate) in_doubt: Option<(Letter, Op)>,
    /// Whether it was sent before this view opened, and nobody said whether it went.
    pub(crate) is_unanswered: bool,
    /// Whether the controls of its formats are out, where they wait behind one.
    pub(crate) shows_formats: bool,
    /// What its box was last drawn as.
    drawn: Option<Shown>,
}

/// Files being read, and what they will weigh in the letter.
pub(crate) struct Coming {
    pub(crate) weight: u64,
    #[expect(dead_code, reason = "dropped, the reading ends")]
    pub(crate) reading: Task<()>,
}

/// What is drawn of a letter's words beside what the host shows by itself.
#[derive(PartialEq, Eq)]
struct Shown {
    words: body::Shown,
    weighs: Weighs,
}

/// What its writer is told of a letter's weight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Weighs {
    /// Nothing, while it is words alone.
    Little,
    RoomFor(String),
    /// By how much it is too large.
    TooMuch(String),
}

pub(crate) async fn files(host: &Host, picked: Vec<Picked>) -> Result<Vec<File>, Error> {
    let mut files = Vec::new();
    for Picked { name, size, file } in picked {
        let whole = ReadFile {
            file,
            offset: 0,
            len: size,
        };
        files.push(File {
            content_type: content_type(&name).to_owned(),
            name,
            bytes: host.ask::<FileRead>(whole).await?,
        });
    }
    Ok(files)
}

impl Draft {
    /// The most bytes it is as a mail, with the files on their way into it.
    fn weight(&self) -> u64 {
        let files = self.files.iter().map(File::weight);
        let coming = self.coming.values().map(|coming| coming.weight);
        self.text.weight() + files.chain(coming).sum::<u64>()
    }

    pub(crate) fn room(&self) -> u64 {
        LARGEST.saturating_sub(self.weight())
    }

    /// How many bytes too many it is as a mail, so that leaving a file of as many out always helps.
    pub(crate) fn is_over_by(&self) -> Option<u64> {
        let over = self.weight().saturating_sub(LARGEST);
        (over > 0).then_some(over)
    }

    pub(crate) fn weighs(&self) -> Weighs {
        if let Some(over) = self.is_over_by() {
            return Weighs::TooMuch(design::byte_size(over));
        }
        match self.text.has_pictures() || !self.files.is_empty() {
            true => Weighs::RoomFor(design::byte_size(file_fits(self.room()))),
            false => Weighs::Little,
        }
    }

    fn shown(&self) -> Shown {
        Shown {
            words: self.text.shown(),
            weighs: self.weighs(),
        }
    }

    pub(crate) fn is_drawn(&mut self, boxes_code: bool) {
        self.text.begins(boxes_code);
        self.drawn = Some(self.shown());
    }

    pub(crate) fn stands_as_drawn(&self) -> bool {
        self.drawn.as_ref() == Some(&self.shown())
    }

    /// A letter to write over one that did not go out.
    pub(crate) fn over(read: &Read, thread: ThreadId) -> Draft {
        let to: Vec<String> = read.to.iter().chain(&read.cc).map(written).collect();
        Draft {
            to: TextField::new(to.join(", ")),
            subject: TextField::new(read.subject.clone()),
            text: Body::over(read),
            thread: Some(thread),
            refers: read.refers.clone(),
            files: read.files.clone(),
            ..Draft::default()
        }
    }

    /// Whether nothing was put in it yet.
    pub(crate) fn is_blank(&self) -> bool {
        let lines = [&self.to, &self.subject];
        let is_blank = lines.into_iter().all(TextField::is_blank) && self.says_nothing();
        is_blank && self.missing.is_empty()
    }

    pub(crate) fn is_untouched(&self) -> bool {
        self.is_blank() && !self.is_busy()
    }

    /// What its record holds of it.
    pub(crate) fn written(&self) -> Written {
        let files = self.text.pictures().chain(&self.files);
        let files = files.map(|file| &file.name).chain(&self.missing);
        let is_in_doubt = self.out.is_some() || self.in_doubt.is_some();
        Written {
            from: self.from,
            to: self.to.text(),
            subject: self.subject.text(),
            text: self.text.words(),
            thread: self.thread,
            refers: self.refers.clone(),
            also: self.also.clone(),
            files: files.cloned().collect(),
            is_unanswered: is_in_doubt || self.is_unanswered,
        }
    }

    /// The letter a record holds, with the files of this one that are still in it and those on their way
    /// into it.
    pub(crate) fn taken_up(self, written: Written) -> Draft {
        let held = self.text.pictures().cloned().chain(self.files);
        let mut files: Vec<File> = held.collect();
        let mut missing = written.files;
        files.retain(|file| {
            let at = missing.iter().position(|name| *name == file.name);
            at.map(|at| missing.remove(at)).is_some()
        });
        let refused = written.is_unanswered.then(|| say!(nobody_said_it_went));
        Draft {
            from: written.from,
            to: TextField::new(written.to),
            subject: TextField::new(written.subject),
            text: Body::saying(&written.text),
            thread: written.thread,
            refers: written.refers,
            also: written.also,
            files,
            missing,
            refused: refused.map(str::to_owned),
            picking: self.picking,
            coming: self.coming,
            in_doubt: self.in_doubt.filter(|_| written.is_unanswered),
            is_unanswered: written.is_unanswered,
            shows_formats: self.shows_formats,
            ..Draft::default()
        }
    }

    /// Has files in it, which are missing no more where they were.
    pub(crate) fn holds(&mut self, files: &[File]) {
        for file in files {
            let at = self.missing.iter().position(|name| *name == file.name);
            at.map(|at| self.missing.remove(at));
        }
    }

    pub(crate) fn says_nothing(&self) -> bool {
        self.text.is_blank() && self.files.is_empty()
    }

    /// Whether it is going out, or a file is still on its way into it.
    pub(crate) fn is_busy(&self) -> bool {
        self.out.is_some() || self.takes_files_in()
    }

    pub(crate) fn takes_files_in(&self) -> bool {
        self.picking.is_some() || !self.coming.is_empty()
    }

    /// Whether it can't go out now: it is going out, a file is on its way into it or has to be put in
    /// again, or it is too large.
    pub(crate) fn waits(&self) -> bool {
        self.is_busy() || !self.missing.is_empty() || self.is_over_by().is_some()
    }

    pub(crate) fn letter(&self, from: &str) -> Result<Letter, String> {
        let to = people(&self.to.text()).map_err(|wrong| words::no_address(&wrong))?;
        if to.is_empty() {
            return Err(say!(say_whom_it_goes_to).to_owned());
        }
        let Says { text, files } = self.text.goes_with(&self.files);
        Ok(Letter {
            from: Person {
                name: String::new(),
                address: from.to_owned(),
            },
            to,
            cc: Vec::new(),
            subject: self.subject.text().trim().to_owned(),
            text,
            answers: self.refers.last().cloned(),
            refers: self.refers.clone(),
            files,
        })
    }

    /// Whether it goes to the others on the mail it answers too: only to those very people its reader
    /// said so of, so a mail that comes meanwhile adds nobody.
    pub(crate) fn goes_to(&self, others: &[Person]) -> bool {
        let said = self.also.iter().eq(others.iter().map(|one| &one.address));
        said && !others.is_empty()
    }

    pub(crate) fn turn(&mut self, others: &[Person]) {
        self.also = match self.goes_to(others) {
            true => Vec::new(),
            false => others.iter().map(|one| one.address.clone()).collect(),
        };
    }

    /// The op that sent this very letter before, where nobody knows what became of it.
    pub(crate) fn in_doubt(&self, letter: &Letter) -> Option<Op> {
        let (sent, op) = self.in_doubt.as_ref()?;
        (sent == letter).then(|| op.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{chart, pdf};

    fn person(name: &str, address: &str) -> Person {
        Person {
            name: name.to_owned(),
            address: address.to_owned(),
        }
    }

    #[test]
    fn an_answer_goes_to_the_others_its_reader_said_so_of_and_to_nobody_who_came_meanwhile() {
        let (jun, lee) = (
            person("Jun", "jun@example.org"),
            person("", "lee@example.com"),
        );
        let mut draft = Draft::default();
        assert!(!draft.goes_to(std::slice::from_ref(&jun)));
        assert!(!draft.goes_to(&[]), "a mail with nobody else on it");
        draft.turn(std::slice::from_ref(&jun));
        assert!(draft.goes_to(std::slice::from_ref(&jun)));
        assert!(!draft.goes_to(&[jun.clone(), lee.clone()]));
        draft.turn(&[jun.clone(), lee.clone()]);
        assert!(draft.goes_to(&[jun.clone(), lee.clone()]));
        draft.turn(&[jun.clone(), lee]);
        assert!(!draft.goes_to(&[jun]));
    }

    #[test]
    fn a_letter_taken_up_has_the_files_still_here_and_names_the_others() {
        let mut held = Draft {
            text: Body::saying("Look here:"),
            files: vec![pdf()],
            ..Draft::default()
        };
        held.text.takes_in(vec![chart()]);
        let written = held.written();
        assert_eq!(written.files, [chart().name, pdf().name]);

        let elsewhere = Draft::default().taken_up(held.written());
        assert_eq!(elsewhere.missing, written.files);
        assert!(elsewhere.waits() && !held.waits());
        assert_eq!(
            elsewhere.written(),
            written,
            "one that has them not says the same"
        );

        let shorter = Written {
            text: "Look:".to_owned(),
            files: vec![chart().name, "terms.txt".to_owned()],
            ..Written::default()
        };
        let mut heard = held.taken_up(shorter);
        assert_eq!(heard.text.words(), "Look:");
        assert_eq!(heard.files, [chart()], "a picture hangs under the words");
        assert_eq!(heard.missing, ["terms.txt"]);
        let terms = File {
            name: "terms.txt".to_owned(),
            ..pdf()
        };
        heard.holds(&[terms]);
        assert!(!heard.waits());
    }

    #[test]
    fn a_letter_nobody_answered_for_says_so_until_it_is_sent_again() {
        let mut draft = Draft {
            text: Body::saying("Here it is."),
            to: TextField::new("mina@example.org"),
            ..Draft::default()
        };
        assert!(!draft.written().is_unanswered);
        let letter = draft.letter("support@example.com").unwrap();
        draft.in_doubt = Some((letter, Op::Close { mailbox: 1 }));
        let opened = Draft::default().taken_up(draft.written());
        assert!(opened.refused.is_some());
        assert!(opened.written().is_unanswered, "and once more after that");
    }

    #[test]
    fn a_letter_written_over_another_is_filled_with_it_and_stays_in_its_thread() {
        let read = Read {
            to: vec![person("Mina Park", "mina@example.org")],
            subject: "Invoice".to_owned(),
            text: "Here it is.".to_owned(),
            refers: vec!["a1@example.org".to_owned(), "b2@example.org".to_owned()],
            ..Read::default()
        };
        let read = read.laid_out(None);
        let draft = Draft::over(&read, 41);
        let letter = draft.letter("support@example.com").unwrap();
        assert_eq!(draft.thread, Some(41));
        assert_eq!((letter.to, letter.subject), (read.to, read.subject));
        assert_eq!(letter.text, read.text);
        assert_eq!(letter.answers.as_deref(), Some("b2@example.org"));
        assert_eq!(letter.refers, read.refers);
    }
}
