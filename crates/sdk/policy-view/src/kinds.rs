//! The kinds of item the ownership program records, as the programs' owned tables claim them (a
//! test holds the two together), what a person calls each, and what its key says one of them is.
use identity_contract::AccountNumber;
use ownership_contract::Linked;
use store::KeyCodec;
use view::Words;
use view::methods::Session;

/// What stands in an item's key after its table's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keyed {
    /// A name that opens nothing: a service's, an address
    Name,
    /// A path from files' root
    Path,
    /// A repository's name
    Repo,
    Account,
    /// A room's id, whose name its program tells
    Room,
    /// A message's id, whose words the `messaging` role tells
    Message,
    /// A repository and a change's number
    Change,
    /// A repository, a change's number and a review's, which its change shows
    Review,
    /// Nothing: the program keeps one
    Alone,
}

/// What an item's key says it is: words of its own, or what the program that keeps it has words for.
pub(crate) enum Said {
    /// The words, and the way under its program that opens it, where it has one
    Words(String, Option<Vec<String>>),
    Account(AccountNumber),
    Room(String),
    Message(String),
}

impl Keyed {
    fn said(self, rest: &mut &[u8]) -> Option<Said> {
        let the_change = |repo: &str, change: u64| Some(forge_contract::change_path(repo, change));
        let (words, way) = match self {
            Keyed::Name => (String::decode_key(rest)?, None),
            Keyed::Path => {
                let path = String::decode_key(rest)?;
                let way = path.split('/').filter(|part| !part.is_empty());
                let way = way.map(str::to_owned).collect();
                (path, Some(way))
            }
            Keyed::Repo => {
                let repo = String::decode_key(rest)?;
                let way = forge_contract::repo_segments(&repo).into_iter();
                let way = way.map(str::to_owned).collect();
                (repo, Some(way))
            }
            Keyed::Account => return AccountNumber::decode_key(rest).map(Said::Account),
            Keyed::Room => return String::decode_key(rest).map(Said::Room),
            Keyed::Message => return String::decode_key(rest).map(Said::Message),
            Keyed::Change => {
                let (repo, change) = <(String, u64)>::decode_key(rest)?;
                (format!("{repo} #{change}"), the_change(&repo, change))
            }
            Keyed::Review => {
                let (repo, change, review) = <(String, u64, u64)>::decode_key(rest)?;
                let words = say!(repo_change_review_review, repo, change, review);
                (words, the_change(&repo, change))
            }
            Keyed::Alone => (say!(every_language).to_owned(), None),
        };
        Some(Said::Words(words, way))
    }
}

/// One kind of owned item: its name in ownership, the program that keeps it, the table and shape of
/// its key there, and its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    pub name: &'static str,
    pub program: &'static str,
    pub label: Words,
    table: &'static str,
    keyed: Keyed,
}

const fn of(
    name: &'static str,
    program: &'static str,
    label: Words,
    (table, keyed): (&'static str, Keyed),
) -> Kind {
    Kind {
        name,
        program,
        label,
        table,
        keyed,
    }
}

const CHAT: &str = "ducktape-industries/chat";
const CONVERSATIONS: &str = "ducktape-industries/conversations";
const FORGE: &str = "ducktape-industries/forge";
const HARNESS: &str = "ducktape-industries/harness";
const EGRESS: &str = "ducktape-industries/egress";
const EMAIL: &str = "ducktape-industries/email";
const FILES: &str = "ducktape-industries/files";
const PROFILE: &str = "ducktape-industries/profile";

pub static KINDS: [Kind; 11] = [
    of(
        "chat.channel",
        CHAT,
        crate::sentences::chat_channels,
        ("channel/", Keyed::Room),
    ),
    of(
        "chat.message",
        CONVERSATIONS,
        crate::sentences::chat_messages,
        ("message-id/", Keyed::Message),
    ),
    of(
        "forge.repo",
        FORGE,
        crate::sentences::forge_repositories,
        ("k/", Keyed::Repo),
    ),
    of(
        "forge.settings",
        FORGE,
        crate::sentences::forge_repository_settings,
        ("f/", Keyed::Repo),
    ),
    of(
        "forge.change",
        FORGE,
        crate::sentences::forge_changes,
        ("o/", Keyed::Change),
    ),
    of(
        "forge.review",
        FORGE,
        crate::sentences::forge_reviews,
        ("v/", Keyed::Review),
    ),
    of(
        "harness.agent-conversation",
        HARNESS,
        crate::sentences::agents_conversations,
        ("conversations/", Keyed::Account),
    ),
    of(
        "egress.service",
        EGRESS,
        crate::sentences::egress_services,
        ("service/", Keyed::Name),
    ),
    of(
        "email.address",
        EMAIL,
        crate::sentences::email_addresses,
        ("a/", Keyed::Name),
    ),
    of(
        "files.path",
        FILES,
        crate::sentences::files_and_folders,
        ("guarded/", Keyed::Path),
    ),
    of(
        "profile.say",
        PROFILE,
        crate::sentences::language_packs,
        ("say", Keyed::Alone),
    ),
];

// The programs that keep owned items, each once, in the order `KINDS` names them.
pub static PROGRAMS: [&str; 8] = [
    CHAT,
    CONVERSATIONS,
    FORGE,
    HARNESS,
    EGRESS,
    EMAIL,
    FILES,
    PROFILE,
];

pub(crate) fn without_screen(program: &str) -> Option<Words> {
    match program {
        EGRESS => Some(crate::sentences::egress_services),
        _ => None,
    }
}

pub fn kind(name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.name == name)
}

/// What `linked` is, its program known by the id the network of `session` runs it under.
pub(crate) fn item(session: &Session, linked: &Linked) -> Option<(&'static Kind, Said)> {
    let keeps = |kind: &&Kind| session.runs_as(kind.program) == linked.program;
    let mut kinds = KINDS.iter().filter(keeps);
    kinds.find_map(|kind| {
        let mut rest = linked.key.strip_prefix(kind.table.as_bytes())?;
        let said = kind.keyed.said(&mut rest)?;
        rest.is_empty().then_some((kind, said))
    })
}
