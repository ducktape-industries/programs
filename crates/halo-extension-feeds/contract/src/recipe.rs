//! How one service is read: the addresses people paste for it, the address read in its place, the
//! form its answer has and where each part of a thing stands in one item of it. It is data, so a
//! service is added without code.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// One service's translation. `{hole}` in `read`, `since` and a part is filled from the address
/// pasted; `{address}` is that address whole.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Recipe {
    pub name: String,
    pub addresses: Vec<String>,
    pub read: String,
    pub headers: Vec<(String, String)>,
    pub form: Form,
    pub parts: Parts,
    pub over: Option<Over>,
    pub skip: Option<String>,
    pub since: Option<String>,
    pub next: Option<Next>,
}

/// The form an answer has, and in a tree the path to its items.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Form {
    Json {
        items: String,
    } = 0,
    Csv = 1,
    /// An iCalendar file, each event an item.
    Calendar = 2,
    Xml {
        items: String,
    } = 3,
}

impl Form {
    /// Whether an item says a part it has no value for, so a part no item says is a part taken away.
    pub fn says_what_is_empty(&self) -> bool {
        match self {
            Form::Json { .. } | Form::Csv => true,
            Form::Calendar | Form::Xml { .. } => false,
        }
    }
}

/// Where each part of a thing stands in one item: steps apart by dots, `*` for each of a list, `|`
/// between places where the first that says something stands, and an address with holes for one that
/// is put together. An empty one: this service has no such part.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Parts {
    pub id: String,
    pub title: String,
    pub words: String,
    pub who: String,
    pub at: String,
    pub created: String,
    pub changed: String,
    pub state: String,
    pub link: String,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Part {
    Id = 0,
    Title = 1,
    Words = 2,
    Who = 3,
    /// When it takes place or is due.
    At = 4,
    /// When it was made at its service.
    Created = 5,
    /// When it last changed there.
    Changed = 6,
    State = 7,
    Link = 8,
}

impl Part {
    pub const ALL: [Part; 9] = [
        Part::Id,
        Part::Title,
        Part::Words,
        Part::Who,
        Part::At,
        Part::Created,
        Part::Changed,
        Part::State,
        Part::Link,
    ];

    pub fn said(self) -> &'static str {
        match self {
            Part::Id => "Number",
            Part::Title => "Title",
            Part::Words => "Text",
            Part::Who => "Who",
            Part::At => "Date",
            Part::Created => "Created",
            Part::Changed => "Changed",
            Part::State => "State",
            Part::Link => "Link",
        }
    }
}

impl Parts {
    pub fn at(&self, part: Part) -> &str {
        match part {
            Part::Id => &self.id,
            Part::Title => &self.title,
            Part::Words => &self.words,
            Part::Who => &self.who,
            Part::At => &self.at,
            Part::Created => &self.created,
            Part::Changed => &self.changed,
            Part::State => &self.state,
            Part::Link => &self.link,
        }
    }

    pub fn put(&mut self, part: Part, path: String) {
        let place = match part {
            Part::Id => &mut self.id,
            Part::Title => &mut self.title,
            Part::Words => &mut self.words,
            Part::Who => &mut self.who,
            Part::At => &mut self.at,
            Part::Created => &mut self.created,
            Part::Changed => &mut self.changed,
            Part::State => &mut self.state,
            Part::Link => &mut self.link,
        };
        *place = path;
    }
}

/// What says that a thing is over: a place in an item, and the words it then says there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Over {
    pub at: String,
    pub says: Vec<String>,
}

/// How a list goes on past its first answer.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Next {
    /// The answer's `link` header names the next address as `rel="next"`.
    LinkHeader = 0,
    /// The answer holds a word at `at`, given back as the parameter `named`.
    Word { named: String, at: String } = 1,
    /// Pages are counted, the first being `first`.
    Page { named: String, first: u32 } = 2,
}

pub type Holes = Vec<(String, String)>;

pub const ADDRESS: &str = "address";

const FIELD: &str = "/?&#";

/// An address as this program compares and reads it: with a scheme, and nothing after it that no
/// server is sent.
pub fn spelled(address: &str) -> String {
    let address = address.trim();
    let address = match address.split_once("://") {
        Some(("webcal", rest)) => format!("https://{rest}"),
        Some(_) => address.to_owned(),
        None => format!("https://{address}"),
    };
    let sent = address.split('#').next().unwrap_or_default();
    sent.to_owned()
}

/// What is compared of an address: its host without `www.`, its path without a slash at the end,
/// and its query only where the other side names one.
fn compared(address: &str, with_query: bool) -> String {
    let after_the_scheme = address.split_once("://").map_or(address, |(_, rest)| rest);
    let (place, query) = match after_the_scheme.split_once('?') {
        Some((place, query)) => (place, Some(query)),
        None => (after_the_scheme, None),
    };
    let place = place.strip_prefix("www.").unwrap_or(place);
    let (host, path) = match place.split_once('/') {
        Some((host, path)) => (host, path.trim_end_matches('/')),
        None => (place, ""),
    };
    let host = match host.contains('{') {
        true => host.to_owned(),
        false => host.to_ascii_lowercase(),
    };
    let place = match path {
        "" => host,
        path => format!("{host}/{path}"),
    };
    match query.filter(|_| with_query) {
        Some(query) => format!("{place}?{query}"),
        None => place,
    }
}

fn filled_by(pattern: &str, address: &str) -> Option<Holes> {
    let with_query = pattern.contains('?');
    let pattern = compared(pattern, with_query);
    let address = compared(address, with_query);
    let mut holes = Holes::new();
    let (mut pattern, mut address) = (pattern.as_str(), address.as_str());
    while let Some((before, rest)) = pattern.split_once('{') {
        address = address.strip_prefix(before)?;
        let (hole, after) = rest.split_once('}')?;
        let ends = address
            .find(|letter| FIELD.contains(letter))
            .unwrap_or(address.len());
        let (said, left) = address.split_at(ends);
        if said.is_empty() {
            return None;
        }
        holes.push((hole.to_owned(), said.to_owned()));
        (pattern, address) = (after, left);
    }
    (pattern == address).then_some(holes)
}

/// A text with each `{hole}` filled, or none where one has nothing to fill it.
pub fn filled(text: &str, hole: impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut whole = String::new();
    let mut left = text;
    while let Some((before, rest)) = left.split_once('{') {
        let (named, after) = rest.split_once('}')?;
        whole.push_str(before);
        whole.push_str(&hole(named)?);
        left = after;
    }
    whole.push_str(left);
    Some(whole)
}

pub fn hole_of(holes: &Holes, named: &str) -> Option<String> {
    let mut held = holes.iter();
    held.find(|(name, _)| name == named)
        .map(|(_, said)| said.clone())
}

impl Recipe {
    /// What an address fills this recipe's holes with, or none where the address is no address of it.
    pub fn takes(&self, address: &str) -> Option<Holes> {
        let address = spelled(address);
        let mut patterns = self.addresses.iter();
        let mut holes = patterns.find_map(|pattern| filled_by(pattern, &address))?;
        holes.push((ADDRESS.to_owned(), address));
        Some(holes)
    }

    /// What keeps this recipe from reading anything, or none.
    pub fn lacks(&self) -> Option<String> {
        let named = [("a name", &self.name), ("an address to read", &self.read)];
        if let Some((what, _)) = named.iter().find(|(_, said)| said.trim().is_empty()) {
            return Some(format!("a recipe has {what}"));
        }
        let nameless = self.parts.id.is_empty() || self.parts.title.is_empty();
        if nameless {
            return Some("a recipe says where a thing's id and title are".to_owned());
        }
        let known: Vec<&str> = self
            .addresses
            .iter()
            .flat_map(|one| holes_in(one))
            .collect();
        let since = self.since.as_deref().unwrap_or_default();
        let asked = holes_in(&self.read).chain(holes_in(since).filter(|hole| *hole != "changed"));
        let mut unknown = asked.filter(|hole| *hole != ADDRESS && !known.contains(hole));
        unknown.next().map(|hole| {
            format!("{{{hole}}} is filled by no address of this recipe: name it in one of them")
        })
    }
}

fn holes_in(text: &str) -> impl Iterator<Item = &str> {
    let mut after_each_opening = text.split('{');
    after_each_opening.next();
    after_each_opening.filter_map(|rest| rest.split_once('}').map(|(hole, _)| hole))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holes(pattern: &str, address: &str) -> Option<Vec<String>> {
        let holes = filled_by(pattern, &spelled(address))?;
        Some(holes.into_iter().map(|(_, said)| said).collect())
    }

    #[test]
    fn an_address_fills_the_holes_of_its_pattern_however_it_was_pasted() {
        let issues = "https://github.com/{owner}/{repo}/issues";
        let outline = Some(vec!["outline".to_owned(), "outline".to_owned()]);
        for pasted in [
            "https://github.com/outline/outline/issues",
            "github.com/outline/outline/issues/",
            " https://www.GitHub.com/outline/outline/issues?q=is%3Aopen#top ",
        ] {
            assert_eq!(holes(issues, pasted), outline, "{pasted}");
        }
        for other in [
            "github.com/outline/outline",
            "github.com/outline/outline/issues/15101",
            "gitlab.com/outline/outline/issues",
            "github.com//outline/issues",
        ] {
            assert_eq!(holes(issues, other), None, "{other}");
        }
    }

    #[test]
    fn a_query_is_compared_only_where_the_pattern_has_one() {
        let channel = "https://www.youtube.com/feeds/videos.xml?channel_id={channel}";
        let pasted = "https://youtube.com/feeds/videos.xml?channel_id=UC1";
        assert_eq!(holes(channel, pasted), Some(vec!["UC1".to_owned()]));
        assert_eq!(holes(channel, "youtube.com/feeds/videos.xml"), None);
    }

    #[test]
    fn a_calendar_address_is_read_over_https() {
        let spelled = spelled("webcal://example.org/events/ical/");
        assert_eq!(spelled, "https://example.org/events/ical/");
    }

    #[test]
    fn a_text_with_a_hole_nothing_fills_is_none() {
        let holes = vec![("repo".to_owned(), "a/b".to_owned())];
        let fill = |text| filled(text, |named| hole_of(&holes, named));
        assert_eq!(fill("x/{repo}/y"), Some("x/a/b/y".to_owned()));
        assert_eq!(fill("x/{owner}/y"), None);
        assert_eq!(fill("plain"), Some("plain".to_owned()));
    }
}
