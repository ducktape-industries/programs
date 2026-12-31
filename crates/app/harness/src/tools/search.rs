//! One search of everything the network's programs keep: several short texts, each asked of every
//! program that finds what it keeps by a text (`store::found`), as the agent that searches.
//!
//! What finding costs depends on the text, and a query's fuel is its asker's too. So each program is
//! read by itself, outside the block, by a query of harness's own (`Searched`): one that can't answer
//! leaves the others' answers standing. Texts that are more together than one read has fuel for are
//! read again one at a time, since a page of `links_found` alone always fits one.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, ProgramId, QueryCtx, code, invalid};
use harness_contract::{Query, SearchPart};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use store::found::{self, FoundBy, FoundLink, is_between_words};

use super::interface::reply_of;
use super::{Act, Entry, Run, Seat, Step, Steps, Tool, entry, object};
use crate::calls::refusal;
use crate::network_list::Finder;
use crate::schema::schema_of;

/// How many texts one search looks for, how many links a program is asked for each, and how many it
/// shows for all of them.
const TEXTS: usize = 6;
const OF_A_TEXT: u32 = 6;
const OF_A_PROGRAM: usize = 8;

/// How many links the whole answer shows, and how many letters of what one says: an answer is sent
/// again with every model call after it.
const OF_AN_ANSWER: usize = 24;
const LETTERS_OF_A_LINK: usize = 160;

/// How many links a page holds that a model asks a program for itself.
const OF_A_PAGE_READ_ON: u64 = 50;

const NOTHING: &str = "nothing that was looked through holds all the words of any of these texts. That does not say it is not there: search once more with other words for it, one word a text, before you say there is none";
const UNFINISHED: &str = "unfinished names what was not looked through to its end and has shown nothing of that text so far: go on there with the query beside it (network_query), and from the next its answer gives while it gives one, before you say there is none";
const MORE: &str = "more_of names the texts its program finds more for than is shown: ask that program with network_query {\"links_found\": {\"text\": \"<the text>\", \"page\": {\"after\": null, \"limit\": 50}}}";
const UNANSWERED: &str =
    "what the programs in unanswered keep was not looked through, so say nothing of what is there";
const UNREAD: &str = "unread is what was not read through, and how to look there";

#[derive(Deserialize)]
pub(crate) struct SearchArgs {
    texts: Vec<String>,
}

/// The texts a search looks for, told apart whatever their case, and those there is no room for.
fn looked_for(texts: &[String]) -> (Vec<String>, Vec<String>) {
    let mut each: Vec<String> = Vec::new();
    for text in texts {
        let text = text.trim();
        let holds_a_word = text.chars().any(|c| !is_between_words(c));
        let is_new = (each.iter()).all(|other| other.to_lowercase() != text.to_lowercase());
        if holds_a_word && is_new {
            each.push(text.to_owned());
        }
    }
    let left_out = each.split_off(each.len().min(TEXTS));
    (each, left_out)
}

/// What of a link holds a text, the best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum Holds {
    Name,
    Words,
    NamePutAway,
}

impl From<FoundBy> for Holds {
    fn from(by: FoundBy) -> Holds {
        match by {
            FoundBy::Name => Holds::Name,
            FoundBy::NamePutAway => Holds::NamePutAway,
            FoundBy::Words | FoundBy::Other(_) => Holds::Words,
        }
    }
}

/// One link a program found: the texts it was found by and how far up it stood, both by their place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Hit {
    address: String,
    name: String,
    beside: String,
    by: Holds,
    texts: BTreeSet<usize>,
    place: usize,
}

/// What one program found, the texts it found more by than is shown, those it has found nothing by yet
/// and has not looked through to the end for, each with where it goes on, and what it left unread.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Finds {
    hits: Vec<Hit>,
    more: BTreeSet<usize>,
    unfinished: BTreeMap<usize, Option<Value>>,
    unread: Option<String>,
}

impl Finds {
    // a page with no link on it says that there is none only where nothing comes after it
    fn found_on(&mut self, text: usize, page: found::Read) {
        let has_more = page.is_short | page.next.is_some();
        if page.links.is_empty() && has_more {
            self.unfinished.insert(text, page.next);
            return;
        }
        self.found_by(text, page.links, has_more);
    }

    fn found_by(&mut self, text: usize, links: Vec<FoundLink>, has_more: bool) {
        if has_more {
            self.more.insert(text);
        }
        for (place, link) in links.into_iter().enumerate() {
            self.add(Hit {
                address: link.address,
                name: link.name,
                beside: link.beside,
                by: link.by.into(),
                texts: BTreeSet::from([text]),
                place,
            });
        }
    }

    // one found again keeps its name over its words
    fn add(&mut self, hit: Hit) {
        let Some(known) = (self.hits.iter_mut()).find(|known| known.address == hit.address) else {
            self.hits.push(hit);
            return;
        };
        known.place = known.place.min(hit.place);
        known.texts.extend(hit.texts);
        if hit.by < known.by {
            known.by = hit.by;
            known.name = hit.name;
            known.beside = hit.beside;
        }
    }

    fn join(&mut self, other: Finds) {
        for hit in other.hits {
            self.add(hit);
        }
        self.more.extend(other.more);
        self.unfinished.extend(other.unfinished);
        self.unread = self.unread.take().or(other.unread);
        self.rank();
    }

    /// The texts it found something by, or may yet.
    fn may_hold(&self) -> BTreeSet<usize> {
        let of_links = self.hits.iter().flat_map(|hit| &hit.texts);
        let others = self.more.iter().chain(self.unfinished.keys());
        of_links.chain(others).copied().collect()
    }

    // first what most texts found, then what is called that, then what stood higher
    fn rank(&mut self) {
        self.hits.sort_by_key(|hit| {
            let first = hit.texts.first().copied();
            (Reverse(hit.texts.len()), hit.by, hit.place, first)
        });
        self.show(OF_A_PROGRAM);
    }

    fn show(&mut self, most: usize) {
        let unshown = self.hits.split_off(self.hits.len().min(most));
        self.more
            .extend(unshown.into_iter().flat_map(|hit| hit.texts));
    }
}

fn args_of(input: Value) -> Result<SearchArgs, Error> {
    serde_json::from_value(input).map_err(|error| invalid(error.to_string()))
}

/// What `part` of a search finds in `program`, as the agent whose call it is.
pub(crate) fn read(
    ctx: &QueryCtx,
    seat: &Seat,
    input: Value,
    program: &str,
    part: SearchPart,
) -> Result<Value, Error> {
    let (texts, _) = looked_for(&args_of(input)?.texts);
    let interface = schema_of(ctx, program)?;
    let ask = |query: &Value| reply_of(ctx, seat.agent, &interface, program, query);
    let unread = || invalid(format!("{program}'s answer does not read as links"));
    let mut finds = Finds::default();
    match part {
        SearchPart::Inside => {
            let answer = ask(&found::inside_query(&texts, OF_A_TEXT))?;
            let inside = found::inside(&answer).ok_or_else(unread)?;
            for (text, (links, more)) in inside.found.into_iter().enumerate() {
                finds.found_by(text, links, more);
            }
            finds.unread = inside.unread;
        }
        SearchPart::Found | SearchPart::Text(_) => {
            for (at, text) in texts.iter().enumerate() {
                let is_asked = match part {
                    SearchPart::Text(one) => at == one as usize,
                    _ => true,
                };
                if is_asked {
                    let answer = ask(&found::query(text, None, u64::from(OF_A_TEXT)))?;
                    let page = found::page(&answer).ok_or_else(unread)?;
                    finds.found_on(at, page);
                }
            }
        }
    }
    finds.rank();
    serde_json::to_value(finds).map_err(|error| invalid(error.to_string()))
}

#[derive(Serialize, Deserialize)]
struct Unanswered {
    program: String,
    text: Option<usize>,
    why: String,
}

/// What one read of a search asks: a program, and which of the texts how.
type Asks = (String, SearchPart);

/// A search as it goes: the reads it waits for, what each program has found, and who could not say. A
/// network that knows no name links go by has its finds told by their address alone.
#[derive(Serialize, Deserialize)]
struct Going {
    #[serde(skip)]
    asks: Vec<Asks>,
    network: Option<String>,
    texts: Vec<String>,
    left_out: Vec<String>,
    found: BTreeMap<String, Finds>,
    unanswered: Vec<Unanswered>,
}

impl Going {
    fn begins(ctx: &QueryCtx, args: &SearchArgs) -> Result<Going, Error> {
        let (texts, left_out) = looked_for(&args.texts);
        if texts.is_empty() {
            return Err(invalid(
                "a search looks for words: give texts, one or two words each",
            ));
        }
        let asks = crate::network_list::finders(ctx)?.into_iter().flat_map(
            |Finder {
                 program,
                 reads_through,
             }| {
                let inside = reads_through.then(|| (program.clone(), SearchPart::Inside));
                [(program, SearchPart::Found)].into_iter().chain(inside)
            },
        );
        let asks: Vec<Asks> = asks.collect();
        if asks.is_empty() {
            return Err(Error::new(
                code::UNSUPPORTED,
                "no program that runs here finds what it keeps by a text",
            ));
        }
        Ok(Going {
            asks,
            network: crosspond_trait::this_chain(ctx).map(|chain| chain.authority()),
            texts,
            left_out,
            found: BTreeMap::new(),
            unanswered: Vec::new(),
        })
    }

    /// With what the reads it waits for answered. It waits for none once all is looked through.
    fn with(mut self, answers: Vec<Result<Vec<u8>, Error>>) -> Going {
        let mut one_by_one = Vec::new();
        for ((program, part), answer) in std::mem::take(&mut self.asks).into_iter().zip(answers) {
            match answer.and_then(|bytes| finds_in(&bytes)) {
                Ok(finds) => self.found.entry(program).or_default().join(finds),
                Err(error) if self.is_too_much_at_once(part, &error) => {
                    let places = (0u32..).take(self.texts.len());
                    let each = places.map(|text| (program.clone(), SearchPart::Text(text)));
                    one_by_one.extend(each);
                }
                Err(error) => self.unanswered.push(Unanswered {
                    program,
                    text: match part {
                        SearchPart::Text(text) => Some(text as usize),
                        _ => None,
                    },
                    why: refusal(&error),
                }),
            }
        }
        self.asks = one_by_one;
        self
    }

    fn run(self, harness: ProgramId, thread: u64, call: String) -> Run {
        if self.asks.is_empty() {
            return Run::Done(self.told());
        }
        let asks = self.asks.iter().map(|(program, part)| {
            let query = Query::Searched {
                thread,
                call: call.clone(),
                program: program.clone(),
                part: *part,
            };
            (harness.clone(), abi::encode(&query))
        });
        Run::Outside {
            asks: asks.collect(),
            then: Box::new(move |_, answers| Ok(self.with(answers).run(harness, thread, call))),
        }
    }

    fn step(self) -> Result<Step, Error> {
        if self.asks.is_empty() {
            return Ok(Step::Done(self.told()));
        }
        let state = serde_json::to_string(&self).map_err(|error| invalid(error.to_string()))?;
        Ok(Step::Reads {
            reads: self.asks.iter().map(abi::encode).collect(),
            so_far: abi::encode(&(&self.asks, state)),
        })
    }

    fn so_far(kept: &[u8]) -> Result<Going, Error> {
        let kept = abi::decode::<(Vec<Asks>, String)>(kept);
        let (asks, state) = kept.map_err(::program::kernel::error_from)?;
        let going = serde_json::from_str(&state).map_err(|error| invalid(error.to_string()))?;
        Ok(Going { asks, ..going })
    }

    fn is_too_much_at_once(&self, part: SearchPart, error: &Error) -> bool {
        (part == SearchPart::Found) & (self.texts.len() > 1) & (error.code == code::TRAP)
    }

    // each program's best before any program's next, so that one that finds much hides no other
    fn fit(&mut self) {
        let shown = |most: usize| -> usize {
            let finds = self.found.values();
            finds.map(|finds| finds.hits.len().min(most)).sum()
        };
        let fits = |most: &usize| shown(*most) <= OF_AN_ANSWER;
        let most = (1..=OF_A_PROGRAM).rev().find(fits).unwrap_or(1);
        for finds in self.found.values_mut() {
            finds.show(most);
        }
    }

    fn told(mut self) -> Value {
        self.fit();
        let named = |texts: &BTreeSet<usize>| -> Vec<&String> {
            texts.iter().filter_map(|at| self.texts.get(*at)).collect()
        };
        let link = |hit: &Hit| {
            let link = match &self.network {
                Some(network) => format!("duck://{network}/{}", hit.address),
                None => hit.address.clone(),
            };
            match hit.by {
                Holds::Name | Holds::NamePutAway => {
                    json!({ "link": link, "name": cut(&hit.name), "beside": hit.beside })
                }
                Holds::Words => {
                    json!({ "link": link, "says": cut(&hit.name), "in": hit.beside })
                }
            }
        };
        let mut holding: Vec<(&String, &Finds)> = (self.found.iter())
            .filter(|(_, finds)| !finds.hits.is_empty())
            .collect();
        holding.sort_by_key(|(_, finds)| {
            let best = &finds.hits[0];
            (Reverse(best.texts.len()), best.by)
        });
        let of_programs = holding.iter().map(|(program, finds)| {
            let links: Vec<Value> = finds.hits.iter().map(link).collect();
            let mut told = json!({ "program": program, "links": links });
            if !finds.more.is_empty() {
                told["more_of"] = json!(named(&finds.more));
            }
            told
        });
        let mut answer = json!({ "found": of_programs.collect::<Vec<Value>>() });

        let texts = &self.texts;
        let held: BTreeSet<usize> = self.found.values().flat_map(Finds::may_hold).collect();
        let nothing: BTreeSet<usize> = (0..texts.len())
            .filter(|text| !held.contains(text))
            .collect();
        let unfinished = self.found.iter().flat_map(|(program, finds)| {
            finds.unfinished.iter().filter_map(move |(at, after)| {
                let text = texts.get(*at)?;
                let query = found::query(text, after.as_ref(), OF_A_PAGE_READ_ON);
                Some(json!({ "program": program, "text": text, "query": query }))
            })
        });
        let unread = (self.found.iter()).filter_map(|(program, finds)| {
            let why = finds.unread.as_ref()?;
            Some(json!({ "program": program, "why": why }))
        });
        let unanswered = self.unanswered.iter().map(|asked| {
            let mut told = json!({ "program": asked.program, "why": asked.why });
            if let Some(text) = asked.text.and_then(|at| self.texts.get(at)) {
                told["text"] = json!(text);
            }
            told
        });
        let lists = [
            ("found_nothing", json!(named(&nothing))),
            ("unfinished", json!(unfinished.collect::<Vec<Value>>())),
            ("unread", json!(unread.collect::<Vec<Value>>())),
            ("unanswered", json!(unanswered.collect::<Vec<Value>>())),
            ("not_searched", json!(self.left_out)),
        ];
        for (name, list) in lists {
            if list != json!([]) {
                answer[name] = list;
            }
        }
        let has_more = holding.iter().any(|(_, finds)| !finds.more.is_empty());
        let notes = [
            (nothing.len() == texts.len(), NOTHING),
            (has_more, MORE),
            (answer.get("unfinished").is_some(), UNFINISHED),
            (answer.get("unread").is_some(), UNREAD),
            (answer.get("unanswered").is_some(), UNANSWERED),
        ];
        let notes = notes.iter().filter(|(holds, _)| *holds);
        let notes: Vec<&str> = notes.map(|(_, note)| *note).collect();
        if !notes.is_empty() {
            answer["note"] = json!(notes.join(". "));
        }
        answer
    }
}

fn cut(said: &str) -> String {
    match said.char_indices().nth(LETTERS_OF_A_LINK) {
        Some((end, _)) => format!("{}…", &said[..end]),
        None => said.to_owned(),
    }
}

fn finds_in(bytes: &[u8]) -> Result<Finds, Error> {
    serde_json::from_slice(bytes).map_err(|error| invalid(error.to_string()))
}

pub(crate) struct Search;

/// A talk's search is asked by the computer that looks up for it, which goes on from step to step.
pub(crate) const ENTRY: Entry = Entry {
    act: Act::Steps(
        super::run::<Search>,
        Steps {
            begins: |ctx, _, input| Going::begins(ctx, &args_of(input)?)?.step(),
            reads: |ctx, seat, input, asked| {
                let asked = abi::decode::<Asks>(asked);
                let (program, part) = asked.map_err(::program::kernel::error_from)?;
                let finds = read(ctx, seat, input, &program, part)?;
                Ok(finds.to_string().into_bytes())
            },
            goes_on: |so_far, read| Going::so_far(so_far)?.with(read).step(),
        },
    ),
    ..entry::<Search>()
};

impl Tool for Search {
    const NAME: &'static str = "network_search";
    const DOING: &'static str = "searching the network";
    const ICON: &'static str = "search";
    const DESCRIPTION: &'static str = concat!(
        "Find where something is on this network, whatever keeps it, in one call: pages, files and the words in them, messages, rooms, tasks, code and its changes, people and agents, and the apps that could be added here. ",
        "Call it first whenever somebody speaks of a thing without its link: before you ask them which one they mean, before you say there is none, before you make a new one, and before you say this network can't do something. ",
        "When a fact changes, such as a price or an hour, call it too: it may be written in several places, and each is wrong until you change it. ",
        "Give several short texts, one or two words each, since a text is found only where all its words stand: what the thing would be called, in the person's language and in English, and another word for the same thing, such as [\"사물함\", \"locker\", \"storage box\"]. ",
        "Each program answers the links it found, by name or by the words that hold it. ",
        "Open what fits and read it before you act on it. ",
        "It finds words, not what they mean: \"we open at ten now\" answers no search for opening hours. So where you need all that was said of something, or what somebody leaves unsaid, read the rooms where it was talked about too.",
    );
    type Args = SearchArgs;

    fn schema() -> Value {
        object(
            json!({
                "texts": {
                    "type": "array",
                    "items": { "type": "string" },
                    "minItems": 1,
                    "maxItems": TEXTS,
                    "description": "the texts to look for, each by itself: one or two words, never a sentence",
                },
            }),
            &["texts"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: SearchArgs) -> Result<Run, Error> {
        let going = Going::begins(ctx, &args)?;
        let harness = ctx.env().program.clone();
        Ok(going.run(harness, seat.thread, seat.call.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(address: &str, by: FoundBy) -> FoundLink {
        FoundLink {
            address: address.to_owned(),
            name: format!("{address} of {by:?}"),
            beside: String::new(),
            by,
        }
    }

    fn addresses(finds: &Finds) -> Vec<&str> {
        let hits = finds.hits.iter();
        hits.map(|hit| hit.address.as_str()).collect()
    }

    #[test]
    fn a_search_takes_each_text_once_and_says_which_it_has_no_room_for() {
        let texts = |texts: &[&str]| -> Vec<String> {
            texts.iter().map(|text| (*text).to_owned()).collect()
        };
        let (each, left_out) = looked_for(&texts(&[" Locker", "locker", "->", "사물함", ""]));
        assert_eq!((each, left_out), (texts(&["Locker", "사물함"]), texts(&[])));
        let (each, left_out) = looked_for(&texts(&["a", "b", "c", "d", "e", "f", "g"]));
        assert_eq!((each.len(), left_out), (TEXTS, texts(&["g"])));
    }

    #[test]
    fn what_most_texts_found_comes_first_and_then_what_is_called_that() {
        let mut finds = Finds::default();
        let (name, words, put_away) = (FoundBy::Name, FoundBy::Words, FoundBy::NamePutAway);
        let first = vec![link("d", put_away), link("a", words), link("b", words)];
        finds.found_by(0, first, false);
        finds.found_by(1, vec![link("c", name), link("b", name)], true);
        finds.rank();
        assert_eq!(addresses(&finds), ["b", "c", "a", "d"]);
        assert_eq!(finds.hits[0].name, "b of Name");
        assert_eq!(finds.more, BTreeSet::from([1]));
    }

    #[test]
    fn a_link_with_no_room_leaves_its_texts_among_those_there_is_more_for() {
        let mut finds = Finds::default();
        let links = (0..OF_A_PROGRAM + 1).map(|at| link(&at.to_string(), FoundBy::Name));
        finds.found_by(2, links.collect(), false);
        assert!(finds.more.is_empty());
        finds.join(Finds::default());
        assert_eq!(finds.hits.len(), OF_A_PROGRAM);
        assert_eq!(finds.more, BTreeSet::from([2]));
    }

    fn going(texts: &[&str]) -> Going {
        Going {
            asks: Vec::new(),
            network: Some("quay-1".to_owned()),
            texts: texts.iter().map(|text| (*text).to_owned()).collect(),
            left_out: Vec::new(),
            found: BTreeMap::new(),
            unanswered: Vec::new(),
        }
    }

    #[test]
    fn an_answer_tells_what_was_found_from_what_was_not_and_from_what_was_not_read() {
        let mut one = going(&["locker", "storage box"]);
        let mut pages = Finds::default();
        let away = link("pages/5", FoundBy::NamePutAway);
        pages.found_by(0, vec![link("pages/4", FoundBy::Words), away], true);
        one.found.insert("pages".to_owned(), pages);
        let forge = Finds {
            unread: Some("one repository is long".to_owned()),
            ..Finds::default()
        };
        one.found.insert("forge".to_owned(), forge);
        one.unanswered.push(Unanswered {
            program: "chat".to_owned(),
            text: Some(1),
            why: "trap: out of fuel".to_owned(),
        });
        let told = one.told();
        let words =
            json!({ "link": "duck://quay-1/pages/4", "says": "pages/4 of Words", "in": "" });
        let away = json!({ "link": "duck://quay-1/pages/5", "name": "pages/5 of NamePutAway", "beside": "" });
        let of_pages = json!({ "program": "pages", "links": [words, away], "more_of": ["locker"] });
        assert_eq!(told["found"], json!([of_pages]));
        assert_eq!(told["found_nothing"], json!(["storage box"]));
        assert_eq!(told["unread"][0]["program"], "forge");
        assert_eq!(told["unanswered"][0]["text"], "storage box");
        assert_eq!(told["note"], [MORE, UNREAD, UNANSWERED].join(". "));

        let nothing = going(&["locker"]).told();
        assert_eq!(nothing["found"], json!([]));
        assert_eq!(nothing["note"], NOTHING);
    }

    #[test]
    fn a_text_whose_page_ends_before_its_program_does_is_not_told_as_found_nowhere() {
        let mut one = going(&["locker key", "storage", "shed"]);
        let mut messages = Finds::default();
        let page = |links: Vec<FoundLink>, next: Option<Value>| found::Read {
            links,
            is_short: false,
            next,
        };
        messages.found_on(0, page(Vec::new(), Some(json!("0a0b"))));
        messages.found_on(1, page(vec![link("rooms/4", FoundBy::Words)], None));
        messages.found_on(2, page(Vec::new(), None));
        let bytes = serde_json::to_vec(&messages).unwrap();
        assert_eq!(finds_in(&bytes).unwrap(), messages);
        one.found.insert("messages".to_owned(), messages);
        let told = one.told();
        let on = json!({ "links_found": {
            "text": "locker key",
            "page": { "after": "0a0b", "limit": OF_A_PAGE_READ_ON },
        } });
        let unended = json!({ "program": "messages", "text": "locker key", "query": on });
        assert_eq!(told["unfinished"], json!([unended]));
        assert_eq!(told["found_nothing"], json!(["shed"]));
        assert_eq!(told["note"], UNFINISHED);

        let mut alone = going(&["locker key"]);
        let mut messages = Finds::default();
        messages.found_on(0, page(Vec::new(), Some(json!("0a0b"))));
        alone.found.insert("messages".to_owned(), messages);
        let told = alone.told();
        assert_eq!(told["found_nothing"], Value::Null);
        assert_eq!(told["note"], UNFINISHED);
    }

    #[test]
    fn a_text_whose_links_all_had_no_room_is_not_told_as_found_nowhere() {
        let mut one = going(&["shop", "locker"]);
        let mut pages = Finds::default();
        let of_the_shop = (0..OF_A_PROGRAM).map(|at| link(&at.to_string(), FoundBy::Name));
        pages.found_by(0, of_the_shop.collect(), false);
        pages.found_by(1, vec![link("locker", FoundBy::Words)], false);
        pages.rank();
        one.found.insert("pages".to_owned(), pages);
        let told = one.told();
        assert_eq!(told["found"][0]["more_of"], json!(["locker"]));
        assert_eq!(told["found_nothing"], Value::Null);
    }

    #[test]
    fn an_answer_has_room_for_so_many_links_and_every_program_shows_its_best() {
        let finds = |links: usize| {
            let mut finds = Finds::default();
            let links = (0..links).map(|at| link(&at.to_string(), FoundBy::Name));
            finds.found_by(0, links.collect(), false);
            finds
        };
        let shown = |told: &Value| -> Vec<usize> {
            let found = told["found"].as_array().unwrap().iter();
            found
                .map(|one| one["links"].as_array().unwrap().len())
                .collect()
        };
        let mut one = going(&["shop"]);
        for program in 0..OF_A_PROGRAM {
            one.found.insert(program.to_string(), finds(OF_A_PROGRAM));
        }
        one.found.insert("rooms".to_owned(), finds(1));
        let told = one.told();
        let shown_now = shown(&told);
        assert_eq!(shown_now.len(), OF_A_PROGRAM + 1);
        assert!(shown_now.iter().sum::<usize>() <= OF_AN_ANSWER, "{told}");
        assert_eq!(told["found"][0]["links"][0]["name"], "0 of Name");
        assert_eq!(told["found"][0]["more_of"], json!(["shop"]));

        let mut alone = going(&["shop"]);
        alone.found.insert("pages".to_owned(), finds(OF_A_PROGRAM));
        let told = alone.told();
        assert_eq!(shown(&told), [OF_A_PROGRAM]);
        assert_eq!(told["found"][0]["more_of"], Value::Null);
    }

    #[test]
    fn what_a_link_says_is_cut_between_two_letters() {
        let whole = "가".repeat(LETTERS_OF_A_LINK);
        assert_eq!(cut(&whole), whole);
        assert_eq!(cut(&format!("{whole}나")), format!("{whole}…"));
    }

    #[test]
    fn texts_that_are_too_much_at_once_are_asked_one_at_a_time_and_a_refusal_is_told() {
        let one = going(&["locker", "storage box"]);
        let trapped = Error::new(code::TRAP, "out of fuel");
        assert!(one.is_too_much_at_once(SearchPart::Found, &trapped));
        assert!(!one.is_too_much_at_once(SearchPart::Text(0), &trapped));
        assert!(!one.is_too_much_at_once(SearchPart::Inside, &trapped));
        assert!(!one.is_too_much_at_once(SearchPart::Found, &invalid("no")));
        assert!(!going(&["locker"]).is_too_much_at_once(SearchPart::Found, &trapped));
    }
}
