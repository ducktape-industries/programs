//! A letter as it lies sealed, which of its files stand in it, and what it weighs as a mail.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Person;

/// What follows the type of a file that stands in its letter: the id it stands under.
const CID: &str = "; cid=";
const PAGE: &str = "text/html";
const PAGE_ID: &str = "letter";
/// The most a mail's own headers take, and the most that stands before each of its parts.
const HEADERS: u64 = 16 << 10;
const HEAD: u64 = 2 << 10;

/// The body of a letter written here; the body of a mail that came is the mail itself, byte for
/// byte as it arrived (RFC 5322).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Letter {
    pub from: Person,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub subject: String,
    /// What it says, for whoever reads no page.
    pub text: String,
    /// The Message-ID it answers, without its angle brackets.
    pub answers: Option<String>,
    /// The Message-IDs of the thread before it, oldest first.
    pub refers: Vec<String>,
    /// What hangs on it, and what stands in it ([`File::goes`]).
    pub files: Vec<File>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct File {
    pub name: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// How a file goes with a letter. A client that knows of no page shows each as a file of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goes<'a> {
    /// It hangs under the words.
    Attached,
    /// It is the words, laid out as a web page.
    Page,
    /// It is a picture, which the page shows where it names `cid:` and this id.
    Picture(&'a str),
}

impl File {
    pub fn page(html: String) -> File {
        File {
            name: "letter.html".to_owned(),
            content_type: format!("{PAGE}{CID}{PAGE_ID}"),
            bytes: html.into_bytes(),
        }
    }

    /// The same file as a picture that stands in the page under this id.
    pub fn standing(self, id: &str) -> File {
        File {
            content_type: format!("{}{CID}{id}", self.kind()),
            ..self
        }
    }

    pub fn goes(&self) -> Goes<'_> {
        match self.content_type.split_once(CID) {
            None => Goes::Attached,
            Some((PAGE, PAGE_ID)) => Goes::Page,
            Some((_, id)) => Goes::Picture(id),
        }
    }

    pub fn kind(&self) -> &str {
        let kind = self.content_type.split(CID).next();
        kind.unwrap_or_default()
    }

    pub fn weight(&self) -> u64 {
        file_weighs(self.bytes.len() as u64)
    }
}

impl Letter {
    pub fn page(&self) -> Option<&str> {
        let page = self.files.iter().find(|file| file.goes() == Goes::Page)?;
        std::str::from_utf8(&page.bytes).ok()
    }

    pub fn attached(&self) -> impl Iterator<Item = &File> {
        let files = self.files.iter();
        files.filter(|file| file.goes() == Goes::Attached)
    }

    /// The most bytes it is as a mail, which is what every mail system counts against
    /// [`LARGEST`](crate::LARGEST).
    pub fn weight(&self) -> u64 {
        letter_weighs(&self.text, &self.files)
    }
}

/// The most bytes a letter of this text and these files is as a mail.
pub fn letter_weighs<'a>(text: &str, files: impl IntoIterator<Item = &'a File>) -> u64 {
    let weights = files.into_iter().map(|file| match file.goes() {
        Goes::Page => words_weigh(file.bytes.len() as u64),
        Goes::Attached | Goes::Picture(_) => file.weight(),
    });
    HEADERS + words_weigh(text.len() as u64) + weights.sum::<u64>()
}

/// What so many bytes of a file are in a mail: base64, in lines of 76 letters.
pub fn file_weighs(bytes: u64) -> u64 {
    HEAD + bytes.div_ceil(57) * 78
}

/// The largest file that weighs no more than this.
pub fn file_fits(room: u64) -> u64 {
    room.saturating_sub(HEAD) / 78 * 57
}

/// The most that so many bytes of words are in a mail: three letters each (quoted-printable), in
/// lines of 76.
pub fn words_weigh(bytes: u64) -> u64 {
    HEAD + bytes.div_ceil(25) * 78
}

#[test]
fn a_file_says_in_its_type_how_it_goes_with_a_letter() {
    let file = File {
        name: "chart.png".into(),
        content_type: "image/png".into(),
        bytes: vec![1; 58],
    };
    assert_eq!((file.goes(), file.kind()), (Goes::Attached, "image/png"));
    let picture = file.clone().standing("picture-1");
    assert_eq!(picture.content_type, "image/png; cid=picture-1");
    assert_eq!(picture.goes(), Goes::Picture("picture-1"));
    assert_eq!(picture.kind(), "image/png");
    let page = File::page("<p>Here it is.</p>".into());
    assert_eq!((page.goes(), page.kind()), (Goes::Page, "text/html"));

    let mut letter = Letter {
        from: Person::default(),
        to: Vec::new(),
        cc: Vec::new(),
        subject: String::new(),
        text: "Here it is.".into(),
        answers: None,
        refers: Vec::new(),
        files: vec![page, picture, file.clone()],
    };
    assert_eq!(letter.page(), Some("<p>Here it is.</p>"));
    assert_eq!(letter.attached().collect::<Vec<_>>(), [&file]);
    let words = HEAD + 78;
    let files = HEAD + 2 * 78;
    assert_eq!(letter.weight(), HEADERS + 2 * words + 2 * files);
    letter.files.remove(0);
    assert_eq!(letter.page(), None);
    assert_eq!(file_fits(file_weighs(57 * 9)), 57 * 9);
    assert_eq!(file_fits(file_weighs(57 * 9) - 1), 57 * 8);
    assert_eq!(file_fits(HEAD - 1), 0);
}
