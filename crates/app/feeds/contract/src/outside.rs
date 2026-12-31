//! A thing outside the network that something here links: how its link is written, and what is known of it.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use outside_trait::{Page, Resource};

use crate::{AccountNumber, Stands, Trouble};

/// The first step of the link of a thing outside. No feed's name begins with it.
pub const OUTSIDE: &str = "https:";

/// The kind people talk at a thing under.
pub const WEB: &str = "web";

/// What a hash stands behind in the path of a thing whose address is too long for one, and its hex digits.
const HASHED: char = '#';
const DIGITS: usize = 64;

/// What a path of this program names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Path {
    /// All there is.
    Feeds,
    /// A thing outside, by its steps with a slash between.
    Thing(String),
    /// A feed's entry by its number.
    Entry { feed: String, n: u64 },
    /// A feed, or what stands above several.
    Feed(String),
}

impl Path {
    /// The first step tells a thing from a feed, whatever follows it: an address may end in a number too.
    pub fn read<S: AsRef<str>>(steps: &[S]) -> Path {
        let steps: Vec<&str> = steps.iter().map(AsRef::as_ref).collect();
        let entry = |(n, feed): (&&str, &[&str])| {
            let n = ducklink::number(n)?;
            let feed = feed.join("/");
            Some(Path::Entry { feed, n })
        };
        match steps.first() {
            None => Path::Feeds,
            Some(&OUTSIDE) => Path::Thing(steps.join("/")),
            Some(_) => {
                let entry = steps.split_last().and_then(entry);
                entry.unwrap_or_else(|| Path::Feed(steps.join("/")))
            }
        }
    }
}

/// The path of a thing whose form is too long: its host, and the form's hash.
pub fn hashed(host: &str, hash: &str) -> String {
    format!("{OUTSIDE}/{host}/{HASHED}{hash}")
}

/// Whether a step is a hash, which nothing after the `#` of an address reads as: it begins with `/` or `!`.
fn is_a_hash(step: &str) -> bool {
    step.strip_prefix(HASHED).is_some_and(|hash| {
        let is_hex = hash.bytes().all(|digit| digit.is_ascii_hexdigit());
        is_hex && hash.len() == DIGITS
    })
}

/// The address of the thing at a path. Slashes that stood side by side in it are one. None where the path is
/// a hash, or names no thing.
pub fn address_of(path: &str) -> Option<String> {
    let place = path.strip_prefix(OUTSIDE)?.strip_prefix('/')?;
    let steps: Vec<&str> = place.split('/').collect();
    let has_no_address = matches!(steps.as_slice(), [_, step] if is_a_hash(step));
    (!has_no_address).then(|| format!("https://{place}"))
}

/// What people talk at: a thing by the id `Thing` has for it.
pub fn web(program: &str, talk: &str) -> Resource {
    Resource::new(program, WEB, talk)
}

/// How a thing stands, by the word of whoever calls it something.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Called {
    /// In a word, such as `open` or `done`.
    pub state: String,
    /// Whether that means it is over.
    pub over: bool,
    pub due: Option<Due>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Due {
    /// `2027-01-07 18:00`, or `2027-01-07` for a whole day.
    pub clock: String,
    /// The zone that clock is of, such as `Pacific/Auckland`. Empty for whichever its reader is in.
    pub zone: String,
}

/// What a service or an account said of a thing.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Said {
    pub title: String,
    pub stands: Option<Stands>,
    /// None where feeds read it at the service.
    pub by: Option<AccountNumber>,
    /// When it was said or last read (ms).
    pub at: u64,
}

/// What a thing's web page says of itself, as the app of an account read it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Shown {
    pub page: Open<Page>,
    pub by: AccountNumber,
    pub at: u64,
}

/// A thing outside whole.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Thing {
    /// Its duck:// address, without the network.
    pub link: String,
    /// The address that opens it, as it was given last.
    pub opens: String,
    /// The service it is at, such as `Figma`, or its host. The address alone says it.
    pub site: String,
    /// What it is called by whichever says so first of its service, `call`, its address and its page.
    pub title: String,
    pub stands: Option<Stands>,
    /// Who brought it in, and when (ms).
    pub by: AccountNumber,
    pub since: u64,
    /// The id people talk at it under, as a `web` of this program.
    pub talk: String,
    pub read: Option<Said>,
    pub called: Option<Said>,
    pub shown: Option<Shown>,
    /// When its service is asked next (ms). None for what is over, and where feeds asks none.
    pub next: Option<u64>,
    pub trouble: Option<Trouble>,
}

/// One place here that links a thing.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LinkedAt {
    /// The duck:// address of the room, task or page, without the network, and what that is called.
    pub place: String,
    pub title: String,
    /// The address of the newest spot of it that links the thing, such as a message.
    pub at: String,
    pub by: AccountNumber,
    /// When (ms).
    pub when: u64,
}

#[test]
fn a_path_names_a_thing_before_it_names_an_entry() {
    let read = |path: &str| Path::read(&path.split('/').collect::<Vec<_>>());
    let thing = "https:/github.com/acme/shop/issues/7";
    assert_eq!(read(thing), Path::Thing(thing.to_owned()));
    let entry = Path::Entry {
        feed: "library-releases/shop-kit".to_owned(),
        n: 7,
    };
    assert_eq!(read("library-releases/shop-kit/7"), entry);
    assert_eq!(read("shop"), Path::Feed("shop".to_owned()));
    assert_eq!(Path::read::<&str>(&[]), Path::Feeds);
    assert_eq!(
        address_of(thing).as_deref(),
        Some("https://github.com/acme/shop/issues/7")
    );
    assert_eq!(address_of(&hashed("example.org", &"3f9a".repeat(16))), None);
    assert_eq!(
        address_of("https:/example.org/#!about").as_deref(),
        Some("https://example.org/#!about")
    );
    assert_eq!(address_of("shop"), None);
}
