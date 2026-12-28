//! A letter as it is written, before anything of it leaves this device: an answer under its thread,
//! or a new letter with whom it goes to.
use email_contract::{File, LARGEST, Letter, Op, Person, ThreadId};
use mail::reading::Read;
use serde::{Deserialize, Serialize};
use view::file_preview::content_type;
use view::methods::{FileRead, Picked, ReadFile};
use view::prelude::*;

use crate::words;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Draft {
    pub(crate) to: TextField,
    pub(crate) subject: TextField,
    pub(crate) text: TextField,
    /// The thread it goes in, for one written over a letter that did not go out.
    pub(crate) thread: Option<ThreadId>,
    /// The Message-IDs of that thread before it, oldest first.
    refers: Vec<String>,
    /// The others on the mail it answers whom its reader has it go to as well.
    also: Vec<String>,
    #[serde(skip)]
    pub(crate) files: Vec<File>,
    #[serde(skip)]
    pub(crate) refused: Option<String>,
    /// Files being picked and read, which its letter waits for.
    #[serde(skip)]
    pub(crate) attaching: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) out: Option<Task<()>>,
    /// The letter sent last and its op, while nobody knows whether a block took it.
    #[serde(skip)]
    pub(crate) in_doubt: Option<(Letter, Op)>,
}

fn written(person: &Person) -> String {
    let Person { name, address } = person;
    match (name.is_empty(), name.contains(parts_people)) {
        (true, _) => address.clone(),
        (false, true) => format!("\"{name}\" <{address}>"),
        (false, false) => format!("{name} <{address}>"),
    }
}

fn parts_people(c: char) -> bool {
    matches!(c, ',' | ';' | '\n')
}

/// Whom a line names: addresses, or names with an address in angle brackets, between commas. The
/// error is the first piece that is no address.
pub(crate) fn people(line: &str) -> Result<Vec<Person>, String> {
    let mut is_quoted = false;
    let pieces = line.split(|c: char| {
        is_quoted ^= c == '"';
        !is_quoted && parts_people(c)
    });
    let pieces = pieces.map(str::trim);
    let named = |piece: &str| {
        let (name, address) = match piece.strip_suffix('>').and_then(|it| it.rsplit_once('<')) {
            Some((name, address)) => (name.trim().trim_matches('"').trim(), address.trim()),
            None => ("", piece),
        };
        let person = Person {
            name: name.to_owned(),
            address: address.to_owned(),
        };
        let is_an_address = email_contract::address(address).is_some();
        is_an_address.then_some(person).ok_or(piece.to_owned())
    };
    let pieces = pieces.filter(|piece| !piece.is_empty());
    pieces.map(named).collect()
}

/// The files picked, read whole, where a letter that holds `put` bytes of others has room for them.
pub(crate) async fn files(host: &Host, picked: Vec<Picked>, put: u64) -> Result<Vec<File>, Error> {
    let sizes = picked.iter().map(|picked| picked.size);
    if sizes.fold(put, u64::saturating_add) > LARGEST {
        return Err(Error::new("invalid_input", say!(these_files_are_too_large)));
    }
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
    /// How many bytes its files take.
    pub(crate) fn put(&self) -> u64 {
        let sizes = self.files.iter().map(|file| file.bytes.len() as u64);
        sizes.sum()
    }

    /// A letter to write over one that did not go out.
    pub(crate) fn over(read: &Read, thread: ThreadId) -> Draft {
        let to: Vec<String> = read.to.iter().chain(&read.cc).map(written).collect();
        Draft {
            to: TextField::new(to.join(", ")),
            subject: TextField::new(read.subject.clone()),
            text: TextField::new(read.text.clone()),
            thread: Some(thread),
            refers: read.refers.clone(),
            files: read.files.clone(),
            ..Draft::default()
        }
    }

    pub(crate) fn is_untouched(&self) -> bool {
        let lines = [&self.to, &self.subject, &self.text];
        let is_blank = lines.into_iter().all(TextField::is_blank);
        is_blank && self.files.is_empty() && !self.is_busy()
    }

    /// Whether it is going out, or a file is still on its way into it.
    pub(crate) fn is_busy(&self) -> bool {
        self.out.is_some() || self.attaching.is_some()
    }

    pub(crate) fn letter(&self, from: &str) -> Result<Letter, String> {
        let to = people(&self.to.text()).map_err(|wrong| words::no_address(&wrong))?;
        if to.is_empty() {
            return Err(say!(say_whom_it_goes_to).to_owned());
        }
        Ok(Letter {
            from: Person {
                name: String::new(),
                address: from.to_owned(),
            },
            to,
            cc: Vec::new(),
            subject: self.subject.text().trim().to_owned(),
            text: self.text.text(),
            answers: self.refers.last().cloned(),
            refers: self.refers.clone(),
            files: self.files.clone(),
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

    fn person(name: &str, address: &str) -> Person {
        Person {
            name: name.to_owned(),
            address: address.to_owned(),
        }
    }

    #[test]
    fn a_line_names_people_by_address_or_by_name_and_address() {
        let line =
            "mina@example.com; Mina Park <mina@example.org>, \"Lee, Jun\" <jun@example.org>,";
        let named = vec![
            person("", "mina@example.com"),
            person("Mina Park", "mina@example.org"),
            person("Lee, Jun", "jun@example.org"),
        ];
        assert_eq!(people(line), Ok(named.clone()));
        let again: Vec<String> = named.iter().map(written).collect();
        assert_eq!(people(&again.join(", ")), Ok(named));
        assert_eq!(people(" "), Ok(Vec::new()));
        assert_eq!(people("mina"), Err("mina".to_owned()));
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
    fn a_letter_written_over_another_is_filled_with_it_and_stays_in_its_thread() {
        let read = Read {
            to: vec![person("Mina Park", "mina@example.org")],
            subject: "Invoice".to_owned(),
            text: "Here it is.".to_owned(),
            refers: vec!["a1@example.org".to_owned(), "b2@example.org".to_owned()],
            ..Read::default()
        };
        let draft = Draft::over(&read, 41);
        let letter = draft.letter("support@example.com").unwrap();
        assert_eq!(draft.thread, Some(41));
        assert_eq!((letter.to, letter.subject), (read.to, read.subject));
        assert_eq!(letter.text, read.text);
        assert_eq!(letter.answers.as_deref(), Some("b2@example.org"));
        assert_eq!(letter.refers, read.refers);
    }
}
