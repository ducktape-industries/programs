//! A page as the entries it holds. Here it is in one of the formats feeds are published in, Atom, RSS and
//! JSON Feed; `calendar` reads a calendar, `list` whatever else is a list by the description somebody gave
//! of it, and `web_page` finds the feed a web page names.
//!
//! Every validator reads every page, and a stranger wrote it. So each costs time by its length and nothing
//! else. The XML is read as it streams by, each event once: no tree is built, no entity a page defines is put in, and nothing goes deeper the deeper
//! its elements stand. Names are matched as they are written, which leaves the title of a picture or of an
//! episode (`media:title`) out of an entry's.
mod calendar;
mod list;
mod table;
mod web_page;

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion, escape};
use serde_json::Value;

pub(crate) use list::may_be_read_by;
pub(crate) use web_page::{feed_named, is_one as is_a_web_page};

use crate::{How, Stands, When, moment, text};

/// The longest id that is kept: what follows tells no two entries apart.
const ID_BYTES: usize = 2_000;
const LINK_BYTES: usize = 2_000;
const TITLE_LETTERS: usize = 300;
const TEXT_LETTERS: usize = 10_000;
/// A state and the name of a zone.
const WORD_LETTERS: usize = 100;
/// Room for a rule that names every day of a year.
const RULE_LETTERS: usize = 1_500;
/// How many of the dates on which an event does not take place are kept, the last of them.
const LEFT_OUT_AT_MOST: usize = 100;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub id: String,
    pub title: String,
    pub author: String,
    pub link: String,
    pub written: Option<u64>,
    pub text: String,
    pub stands: Option<Stands>,
    /// By when it is over, where that is said.
    pub ends: Option<String>,
}

/// How much a page holds of everything there is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Holds {
    /// What is newest, so an entry it no longer holds may stand as it was.
    Newest,
    /// All that is ahead, so one it no longer holds was taken away.
    Everything,
    /// One entry, the only one there is.
    One,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Read {
    /// The oldest first.
    pub items: Vec<Item>,
    pub holds: Holds,
    /// What a calendar calls itself.
    pub called: Option<String>,
}

/// What a page says of an entry, before it is known which of it stands for what.
#[derive(Default)]
struct Said {
    id: String,
    link: String,
    title: String,
    author: String,
    published: String,
    updated: String,
    summary: String,
    content: String,
    stands: Option<Stands>,
    ends: Option<String>,
}

fn first_said<const N: usize>(said: [&str; N]) -> &str {
    let mut said = said.into_iter().map(str::trim);
    said.find(|said| !said.is_empty()).unwrap_or_default()
}

fn short(said: &str, bytes: usize) -> &str {
    &said[..said.floor_char_boundary(bytes)]
}

/// How an entry stands, each part no longer than somebody reads: it is kept for as long as its feed is
/// followed.
fn of_a_length(said: Stands) -> Stands {
    let at = said.at.map(|at| {
        let mut left_out = at.left_out;
        left_out.sort();
        left_out.dedup();
        let too_many = left_out.len().saturating_sub(LEFT_OUT_AT_MOST);
        When {
            clock: at.clock,
            zone: text::cut(&at.zone, WORD_LETTERS),
            repeats: text::cut(&at.repeats, RULE_LETTERS),
            left_out: left_out.split_off(too_many),
        }
    });
    Stands {
        state: text::cut(&text::line(&said.state), WORD_LETTERS),
        at,
        ..said
    }
}

impl Said {
    /// None for an entry that says nothing by which it could be known again.
    fn item(self) -> Option<Item> {
        let words = text::cut(first_said([&self.content, &self.summary]), TEXT_LETTERS);
        let first_line = words.lines().next().unwrap_or_default();
        let title = text::line(&self.title);
        let id = first_said([&self.id, &self.link, &title, first_line]);
        let id = short(id, ID_BYTES).to_owned();
        if id.is_empty() {
            return None;
        }
        let link = match self.link.trim() {
            link if link.len() <= LINK_BYTES => link.to_owned(),
            _ => String::new(),
        };
        let title = text::cut(first_said([&title, first_line, &link, &id]), TITLE_LETTERS);
        Some(Item {
            id,
            title,
            author: text::cut(&text::line(&self.author), TITLE_LETTERS),
            link,
            written: moment::read(first_said([&self.published, &self.updated])),
            text: words,
            stands: self.stands.map(of_a_length),
            ends: self.ends,
        })
    }
}

/// What a service says, which may write it as HTML without saying so.
fn plain(said: String) -> String {
    let is_one_line = !said.contains('\n');
    let has_marks = said.contains("</") || said.contains("<br");
    match said.starts_with("<p") || (is_one_line && has_marks) {
        true => text::of_html(&said),
        false => said,
    }
}

/// The entries of a page, or what it is instead of something that has any.
pub(crate) fn read(how: &How, page: &str) -> Result<Read, String> {
    let said = match how {
        How::List(list) => return list::read(list, page),
        How::Standard if calendar::is_one(page) => return calendar::read(page),
        How::Standard if page.trim_start().starts_with('{') => of_json(page)?,
        How::Standard => of_xml(page)?,
    };
    Ok(Read {
        items: oldest_first(said.into_iter().filter_map(Said::item).collect()),
        holds: Holds::Newest,
        called: None,
    })
}

/// Entries as their page has them, which most begin with the newest.
fn oldest_first(mut items: Vec<Item>) -> Vec<Item> {
    let written = |item: Option<&Item>| item.and_then(|item| item.written);
    let begins_with_the_oldest = match (written(items.first()), written(items.last())) {
        (Some(first), Some(last)) => first < last,
        _ => false,
    };
    if !begins_with_the_oldest {
        items.reverse();
    }
    items
}

fn of_json(page: &str) -> Result<Vec<Said>, String> {
    let page: Value = serde_json::from_str(page).map_err(|why| format!("no JSON: {why}"))?;
    let of = |value: &Value, name: &str| match value.get(name) {
        Some(Value::String(said)) => said.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    };
    if !of(&page, "version").contains("jsonfeed.org") {
        return Err(
            "JSON and no JSON Feed, so a description has to say where its parts stand".to_owned(),
        );
    }
    let items = page.get("items").and_then(Value::as_array);
    let items = items.ok_or("a JSON Feed without its items")?;
    let said = |item: &Value| {
        let authors = item.get("authors").and_then(|authors| authors.get(0));
        let author = authors.or_else(|| item.get("author"));
        let html = text::of_html(&of(item, "content_html"));
        Said {
            id: of(item, "id"),
            link: of(item, "url"),
            title: of(item, "title"),
            author: author.map(|author| of(author, "name")).unwrap_or_default(),
            published: of(item, "date_published"),
            updated: of(item, "date_modified"),
            summary: of(item, "summary"),
            content: first_said([&of(item, "content_text"), &html]).to_owned(),
            stands: None,
            ends: None,
        }
    };
    Ok(items.iter().map(said).collect())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Atom,
    Rss,
}

/// How what an element holds is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Words {
    Plain,
    Html,
    /// HTML whose marks are elements of the page.
    Xhtml,
}

struct Page<'p> {
    events: Reader<&'p [u8]>,
    format: Format,
    /// The prefix the root has, its colon included, which its own names then have too.
    prefix: String,
}

fn of_xml(page: &str) -> Result<Vec<Said>, String> {
    let mut events = Reader::from_str(page);
    let config = events.config_mut();
    config.expand_empty_elements = true;
    config.allow_dangling_amp = true;
    let root = loop {
        match events.read_event() {
            Ok(Event::Start(root)) => break root,
            Ok(Event::Eof) => return Err("neither XML nor JSON".to_owned()),
            Ok(_) => {}
            Err(why) => return Err(format!("no XML: {why}")),
        }
    };
    let name = root.name().0.to_owned();
    let (prefix, local) = name.split_at(name.find(':').map_or(0, |colon| colon + 1));
    let format = match local {
        "feed" => Format::Atom,
        "rss" | "RDF" => Format::Rss,
        local if local.eq_ignore_ascii_case("html") => {
            return Err(match feed_named(page) {
                Some(at) => format!(
                    "a web page. The feed it names is at {at}: where that is the one meant, change takes its address"
                ),
                None => "a web page, and it names no feed of its own in its head".to_owned(),
            });
        }
        _ => return Err(format!("a page of `{name}`, neither Atom nor RSS")),
    };
    let prefix = match format {
        Format::Atom => prefix.to_owned(),
        Format::Rss => String::new(),
    };
    let mut page = Page {
        events,
        format,
        prefix,
    };
    page.entries()
}

impl<'p> Page<'p> {
    fn next(&mut self) -> Result<Event<'p>, String> {
        match self.events.read_event() {
            Ok(Event::Eof) => Err("a page that breaks off before its end".to_owned()),
            Ok(event) => Ok(event),
            Err(why) => Err(format!("XML that breaks off: {why}")),
        }
    }

    fn named<'s>(&self, start: &'s BytesStart<'_>) -> &'s str {
        let name = start.name().0;
        name.strip_prefix(self.prefix.as_str()).unwrap_or_default()
    }

    /// All entries, up to the end of the root. RSS has them in the root or in a channel there.
    fn entries(&mut self) -> Result<Vec<Said>, String> {
        let mut entries = Vec::new();
        let mut channels = 0;
        loop {
            match self.next()? {
                Event::Start(start) => match (self.format, self.named(&start)) {
                    (Format::Atom, "entry") | (Format::Rss, "item") => entries.push(self.entry()?),
                    (Format::Rss, "channel") => channels += 1,
                    _ => drop(self.within(Words::Plain)?),
                },
                Event::End(_) if channels == 0 => return Ok(entries),
                Event::End(_) => channels -= 1,
                _ => {}
            }
        }
    }

    fn entry(&mut self) -> Result<Said, String> {
        let mut said = Said::default();
        loop {
            match self.next()? {
                Event::Start(start) => self.part(&start, &mut said)?,
                Event::End(_) => return Ok(said),
                _ => {}
            }
        }
    }

    /// Reads one element of an entry whole. Of two that say the same the first counts.
    fn part(&mut self, start: &BytesStart<'p>, said: &mut Said) -> Result<(), String> {
        let (into, words) = match (self.format, self.named(start)) {
            (Format::Atom, "id") | (Format::Rss, "guid") => (&mut said.id, Words::Plain),
            (Format::Atom, "title") => (&mut said.title, written_as(start)),
            (Format::Atom, "summary") => (&mut said.summary, written_as(start)),
            (Format::Atom, "content") => (&mut said.content, written_as(start)),
            (Format::Atom, "published") | (Format::Rss, "pubDate" | "dc:date") => {
                (&mut said.published, Words::Plain)
            }
            (Format::Atom, "updated") => (&mut said.updated, Words::Plain),
            (Format::Atom, "link") => {
                self.within(Words::Plain)?;
                let rel = attribute(start, "rel").unwrap_or_else(|| "alternate".to_owned());
                if said.link.is_empty() && rel == "alternate" {
                    said.link = attribute(start, "href").unwrap_or_default();
                }
                return Ok(());
            }
            (Format::Atom, "author") => {
                let name = self.name_of_a_person()?;
                keep(&mut said.author, name);
                return Ok(());
            }
            (Format::Rss, "title") => (&mut said.title, Words::Html),
            (Format::Rss, "description") => (&mut said.summary, Words::Html),
            (Format::Rss, "content:encoded") => (&mut said.content, Words::Html),
            (Format::Rss, "link") => (&mut said.link, Words::Plain),
            (Format::Rss, "author" | "dc:creator") => (&mut said.author, Words::Plain),
            _ => return self.within(Words::Plain).map(drop),
        };
        keep(into, self.within(words)?);
        Ok(())
    }

    fn name_of_a_person(&mut self) -> Result<String, String> {
        let mut name = String::new();
        loop {
            match self.next()? {
                Event::Start(start) if self.named(&start) == "name" => {
                    keep(&mut name, self.within(Words::Plain)?);
                }
                Event::Start(_) => drop(self.within(Words::Plain)?),
                Event::End(_) => return Ok(name),
                _ => {}
            }
        }
    }

    /// What the element that was just opened says, up to its end, as a person reads it.
    fn within(&mut self, words: Words) -> Result<String, String> {
        let mut said = String::new();
        let mut deep = 0;
        loop {
            let piece = match self.next()? {
                Event::Start(start) => {
                    deep += 1;
                    mark(&mut said, words, "<", start.local_name().into_inner());
                    continue;
                }
                Event::End(_) if deep == 0 => break,
                Event::End(end) => {
                    deep -= 1;
                    mark(&mut said, words, "</", end.local_name().into_inner());
                    continue;
                }
                Event::Text(text) => text.xml10_content(),
                Event::CData(text) => text.xml10_content(),
                Event::GeneralRef(name) => match name.resolve_char_ref() {
                    Ok(Some(letter)) => letter.to_string().into(),
                    _ => match escape::resolve_html5_entity(&name) {
                        Some(letters) => letters.into(),
                        None => format!("&{};", &*name).into(),
                    },
                },
                _ => continue,
            };
            match words {
                Words::Xhtml => said.push_str(&escape::partial_escape(&*piece)),
                Words::Plain | Words::Html => said.push_str(&piece),
            }
        }
        Ok(match words {
            Words::Plain => said,
            Words::Html | Words::Xhtml => text::of_html(&said),
        })
    }
}

fn mark(said: &mut String, words: Words, opens: &str, name: &str) {
    if words != Words::Plain {
        said.extend([opens, name, ">"]);
    }
}

fn keep(into: &mut String, said: String) {
    if into.trim().is_empty() {
        *into = said;
    }
}

fn written_as(start: &BytesStart<'_>) -> Words {
    match attribute(start, "type").as_deref() {
        Some("html" | "text/html") => Words::Html,
        Some("xhtml" | "application/xhtml+xml") => Words::Xhtml,
        _ => Words::Plain,
    }
}

/// An attribute's value, and where it can't be read as XML has it, as it stands there.
fn attribute(start: &BytesStart<'_>, name: &str) -> Option<String> {
    let mut attributes = start.attributes();
    let mut each = attributes.with_checks(false).flatten();
    let held = each.find(|attribute| attribute.key.0 == name)?;
    let value = held.normalized_value(XmlVersion::Implicit1_0);
    Some(value.unwrap_or(held.value).into_owned())
}
