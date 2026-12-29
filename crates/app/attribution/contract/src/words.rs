//! A notice's words. The program that reported it gives them when it is read: it names the tags of
//! its query and reply (`WordsAsk`) with each report, and answers the role alone (`for_the_seat`),
//! which hands them on to the one the notice concerns.
use std::collections::BTreeMap;

use abi::open::{Later, Open};
use borsh::schema::{Declaration, Definition, Fields, add_definition};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{BlobId, Cause, Error, Origin, ProgramId, QueryCtx, unauthorized};

use crate::{AccountNumber, Actor, Change, Kind, Notice, Object, Reason, Source};

/// The tag of the query that takes one `Reported`, and of the reply that answers `Option<Words>`, or
/// `Option<Open<Drawn>>` where the program reports with `ReportDrawn`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WordsAsk {
    pub query: u8,
    pub reply: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NoticeFiled {
    pub program: ProgramId,
    pub item: String,
    /// What the item is called, whatever its notice says of it.
    pub title: String,
    /// Where a message was said, as the links of the program that keeps it spell the place.
    pub conversation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NoticeWords {
    pub title: String,
    pub body: String,
    /// What it opens, a `duck://` path on this network without the network; a ring's answers it.
    pub link: Option<String>,
    /// The item a list keeps it under; none where it is about nothing a program shows.
    pub filed: Option<NoticeFiled>,
    /// A ring's alone: the link, spelled as `link` is, that leaves what the recipient answered.
    pub leave: Option<String>,
    /// Someone waits for what the recipient alone can do, and the notice stands until it is done.
    pub waits: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NoticePicture {
    pub content_type: String,
    pub size: u64,
    pub chunks: Vec<BlobId>,
}

/// What was said, where its readers alone open it: the name of the form it is in, which says what
/// `message` is (conversations' `SealedPost` an MLS message as the network holds it, email's `Noted` a
/// mail without its body). A device opens it with what that program's view lent it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NoticeSealed {
    pub form: String,
    pub message: Vec<u8>,
}

/// What a notice of something someone said is made of, for a reader that draws it: whose face, the
/// text alone, the picture, and what a typed answer is sent as.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NoticeSaid {
    pub by: Option<AccountNumber>,
    pub room: Option<String>,
    pub text: String,
    pub picture: Option<NoticePicture>,
    pub answer: Option<Vec<u8>>,
    /// There where `text` is not what was said, for it was said sealed.
    pub sealed: Later<Option<NoticeSealed>>,
}

/// A notice's words and what it is made of, as the program that reported it gives both at once.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NoticeDrawn {
    pub words: Open<NoticeWords>,
    pub said: Option<Open<NoticeSaid>>,
    /// Of a reply, its thread in the conversation the notice was said in: its root's seq.
    pub thread: Later<Option<u64>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Worded {
    pub notice: Notice,
    pub stands: bool,
    /// For what took a notice back, the number of the notice it ends.
    pub ends: Option<u64>,
    /// None where the program that reported it has nothing left to say of it.
    pub words: Option<NoticeWords>,
}

/// `Worded` for a reader no Set of this network brings along, such as a phone's app: what it does
/// not know costs it that part alone.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Told {
    pub notice: Open<Notice>,
    pub stands: bool,
    pub ends: Option<u64>,
    pub words: Option<Open<NoticeWords>>,
    pub said: Later<Option<(ProgramId, Open<NoticeSaid>)>>,
    /// As `NoticeDrawn` gives it.
    pub thread: Later<Option<u64>>,
    /// When its change was recorded, in Unix milliseconds; none of one from before the role kept that.
    pub at: Later<Option<u64>>,
}

/// A page of what an account was told, each notice finished and the quiet ones left out.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToldPage {
    pub height: u64,
    pub items: Vec<Open<Told>>,
    /// The last of the account's notices this page went through, quiet ones among them: what its
    /// reader goes on after.
    pub through: u64,
    /// Whether the account has notices past `through`.
    pub more: bool,
}

impl From<Worded> for Told {
    fn from(worded: Worded) -> Told {
        Told {
            notice: Open::from(worded.notice),
            stands: worded.stands,
            ends: worded.ends,
            words: worded.words.map(Open::from),
            said: Later(None),
            thread: Later(None),
            at: Later(None),
        }
    }
}

impl NoticeWords {
    /// These words once what they tell of, said sealed, was opened on the device. `instead` is the text that stood
    /// for it (`NoticeSaid::text`), in whose place its first line comes. Where no account wrote it `by` names who
    /// did, and stands above all they said.
    pub fn opened(self, instead: &str, by: Option<String>, text: &str) -> NoticeWords {
        if let Some(by) = by {
            return NoticeWords {
                title: by,
                body: text.to_owned(),
                ..self
            };
        }
        let line = text.lines().next().unwrap_or_default();
        let before = self.body.strip_suffix(instead).unwrap_or_default();
        NoticeWords {
            body: format!("{before}{line}"),
            ..self
        }
    }
}

/// A change as the program that reported it is asked its words. What it is made of stands in that
/// program's interface under names of its own (`NoticeChange`), as `NoticeWords` does, so a program
/// with a `Change` or a `Kind` of its own takes the question too.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize)]
pub struct Reported(pub Change);

impl BorshSchema for Reported {
    fn declaration() -> Declaration {
        format!("Notice{}", Change::declaration())
    }

    fn add_definitions_recursively(definitions: &mut BTreeMap<Declaration, Definition>) {
        let mut own = BTreeMap::new();
        Change::add_definitions_recursively(&mut own);
        let named = |declared: &Declaration| {
            let mut name = String::new();
            for part in declared.split_inclusive(['<', '>', ',', ' ', '(', ')', '[', ']', ';']) {
                let word = part.trim_end_matches(|end: char| !end.is_alphanumeric());
                if let Some(Definition::Struct { .. } | Definition::Enum { .. }) = own.get(word) {
                    name.push_str("Notice");
                }
                name.push_str(part);
            }
            name
        };
        for (declared, definition) in &own {
            let mut definition = definition.clone();
            match &mut definition {
                Definition::Struct { fields } => match fields {
                    Fields::NamedFields(fields) => {
                        fields.iter_mut().for_each(|(_, of)| *of = named(of));
                    }
                    Fields::UnnamedFields(fields) => {
                        fields.iter_mut().for_each(|of| *of = named(of));
                    }
                    Fields::Empty => {}
                },
                Definition::Enum { variants, .. } => {
                    variants.iter_mut().for_each(|(_, _, of)| *of = named(of));
                }
                Definition::Sequence { elements, .. } => *elements = named(elements),
                Definition::Tuple { elements } => {
                    elements.iter_mut().for_each(|of| *of = named(of));
                }
                Definition::Primitive(_) => {}
            }
            add_definition(named(declared), definition, definitions);
        }
    }
}

pub fn for_the_seat(ctx: &QueryCtx) -> Result<(), Error> {
    let env = ctx.env();
    let asked_by_the_seat = match &env.origin {
        Origin::Root => true,
        Origin::Program(asking) => env.role(crate::ROLE).is_ok_and(|seat| seat == asking),
        Origin::Signed(_) => false,
    };
    match asked_by_the_seat {
        true => Ok(()),
        false => Err(unauthorized(
            "a notice's words are read at the notifications role, by the one it concerns",
        )),
    }
}

impl WordsAsk {
    pub fn of<Q: BorshSerialize>(
        query: impl FnOnce(Box<Reported>) -> Q,
        reply: &impl BorshSerialize,
    ) -> Result<WordsAsk, Error> {
        let tag = |value: Vec<u8>| value.first().copied().unwrap_or_default();
        let any = Box::new(Reported(Change {
            seq: 0,
            source: Source {
                program: ProgramId::default(),
                object: Object::new("any", "any")?,
            },
            revision: 0,
            recipient: 0,
            reason: Reason::Mention,
            kind: Kind::Added,
            detail: Vec::new(),
            actor: Actor::System,
            cause: Cause::Direct,
            height: 0,
        }));
        Ok(WordsAsk {
            query: tag(abi::encode(&query(any))),
            reply: tag(abi::encode(reply)),
        })
    }
}

impl NoticeWords {
    /// A notice of `program`'s own `item`, called `called`, which its link opens.
    pub fn of(
        program: &ProgramId,
        item: &[String],
        called: String,
        title: String,
        body: String,
    ) -> NoticeWords {
        let tail: Vec<&str> = item.iter().map(String::as_str).collect();
        NoticeWords {
            title,
            body,
            link: ducklink::path(program, &tail),
            filed: Some(NoticeFiled {
                program: program.clone(),
                item: item.join("/"),
                title: called,
                conversation: None,
            }),
            leave: None,
            waits: false,
        }
    }

    /// The words of a notice whose program gives none: the program, why it was told and of what.
    pub fn plain(change: &Change) -> NoticeWords {
        let Source { program, object } = &change.source;
        let called = program.rsplit('/').next().unwrap_or(program);
        NoticeWords {
            title: called.to_owned(),
            body: format!(
                "{}: {} {}",
                change.reason.said(),
                object.kind(),
                object.id()
            ),
            link: None,
            filed: None,
            leave: None,
            waits: false,
        }
    }
}

impl Reason {
    pub fn said(&self) -> String {
        match self {
            Reason::Mention => "Mentioned you".into(),
            Reason::Assignment => "Assigned to you".into(),
            Reason::Authorship | Reason::Ownership => "Yours".into(),
            Reason::Credit => "Credited to you".into(),
            Reason::Result => "A result for you".into(),
            Reason::Report => "A report for you".into(),
            Reason::Defined(word) => word.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(BorshSchema)]
    #[expect(
        dead_code,
        reason = "a program's own types, of which only the names are read"
    )]
    struct Kind {
        page: String,
    }

    #[derive(BorshSchema)]
    #[expect(
        dead_code,
        reason = "a program's own types, of which only the names are read"
    )]
    enum Asked {
        Kind(Kind),
        Words { change: Box<Reported> },
    }

    #[test]
    fn a_program_with_a_kind_of_its_own_is_asked_the_words_of_a_change() {
        let mut read = BTreeMap::new();
        Asked::add_definitions_recursively(&mut read);
        let mut own = BTreeMap::new();
        Change::add_definitions_recursively(&mut own);
        for name in [
            "Change", "Source", "Object", "Reason", "Kind", "Actor", "Cause",
        ] {
            assert!(own.contains_key(name), "{name}");
            assert!(read.contains_key(&format!("Notice{name}")), "{name}");
        }
        let Some(Definition::Struct {
            fields: Fields::NamedFields(fields),
        }) = read.get("NoticeChange")
        else {
            panic!("a change is a struct of named fields");
        };
        for (field, of) in fields {
            assert!(
                read.contains_key(of),
                "{field} is of {of}, declared nowhere"
            );
        }
    }
}
