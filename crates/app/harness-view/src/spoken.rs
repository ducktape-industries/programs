//! What was said to a conversation and by it, in order, read from the moments harness tells: each
//! ask, and each thing it posted or ended its turn on, with which ask that answers.
use std::collections::BTreeMap;
use std::rc::Rc;

use ::conversation::document::{Mentions, read};
use abi::open::Open;
use harness_contract::{GistTold, Moment, Place, Principal, SAID_PRIVATELY, Spot};
use messaging_trait::message::{Block, Mark, every_block};
use view::accounts::Names;
use view::labels::Labels;

use crate::places::is_a_room;
use crate::ui::said::Text;
use crate::words::{Called, first_words, quoted};

/// Words said, read once: their blocks and the links that stand bare in them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Words {
    pub blocks: Rc<Vec<Block>>,
    pub bare: Rc<Vec<String>>,
}

impl Words {
    pub(crate) fn of(text: &str) -> Words {
        let blocks = messaging_trait::parse_message(text);
        let read = read(&blocks, &Names::default(), Mentions::NameOnly);
        Words {
            bare: Rc::new(markdown::labels::bare_links(&read)),
            blocks: Rc::new(blocks),
        }
    }

    /// What an agent thinks, none of it bold: some models begin each thought on a line that is.
    pub(crate) fn of_a_thought(text: &str) -> Words {
        let mut words = Words::of(text);
        for block in Rc::make_mut(&mut words.blocks) {
            let (Block::Paragraph(spans) | Block::Quote(spans)) = block else {
                continue;
            };
            for span in spans {
                span.marks.retain(|mark| *mark != Mark::Bold);
            }
        }
        words
    }

    pub(crate) fn mentioned(&self) -> impl Iterator<Item = u64> {
        let spans = every_block(&self.blocks).flat_map(Block::spans);
        let marks = spans.flat_map(|span| &span.marks);
        marks.filter_map(|mark| match mark {
            Mark::Mention(Principal::Account(account)) => Some(*account),
            _ => None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ask {
    pub key: String,
    pub time: u64,
    pub by: Option<u64>,
    pub name: Option<String>,
    pub at: Option<Spot>,
    pub words: Words,
    /// Whether harness told that it was said in private in place of what was said.
    is_kept_from_the_reader: bool,
    /// Where a post answers it, nowhere where no answer is owed.
    answered_at: Vec<Place>,
}

impl Ask {
    pub(crate) fn is_answered_by(&self, post: &Post) -> bool {
        let mut said_at = post.at.iter().chain(&post.linked);
        said_at.any(|place| self.answered_at.contains(place))
    }

    fn is_owed(&self) -> bool {
        !self.answered_at.is_empty()
    }

    pub(crate) fn is_a_notice(&self) -> bool {
        self.at.is_some() && !self.is_owed()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Post {
    pub key: String,
    pub time: u64,
    pub at: Option<Place>,
    linked: Vec<Place>,
    pub words: Words,
    pub is_the_end: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Spoken {
    Asked(Ask),
    Posted(Post),
}

impl Spoken {
    pub(crate) fn time(&self) -> u64 {
        match self {
            Spoken::Asked(ask) => ask.time,
            Spoken::Posted(post) => post.time,
        }
    }

    pub(crate) fn key(&self) -> &str {
        match self {
            Spoken::Asked(ask) => &ask.key,
            Spoken::Posted(post) => &post.key,
        }
    }

    pub(crate) fn words(&self) -> &Words {
        match self {
            Spoken::Asked(ask) => &ask.words,
            Spoken::Posted(post) => &post.words,
        }
    }

    fn is_an_ask(&self) -> bool {
        matches!(self, Spoken::Asked(_))
    }

    pub(crate) fn accounts(&self) -> impl Iterator<Item = u64> {
        let by = match self {
            Spoken::Asked(ask) => ask.by,
            Spoken::Posted(_) => None,
        };
        by.into_iter().chain(self.words().mentioned())
    }
}

fn called_off(text: &str) -> &str {
    let mut said = text.trim_start();
    while let Some((_, rest)) = said.strip_prefix("<@").and_then(|to| to.split_once('>')) {
        said = rest.trim_start();
    }
    said
}

/// Words read before, by what they were read from.
type Held = BTreeMap<String, Words>;

fn read_of(moment: &Moment, held: &mut Held) -> Vec<Spoken> {
    let Moment {
        seq, time, told, ..
    } = moment;
    let mut words = |key: &str, text: &str| held.remove(key).unwrap_or_else(|| Words::of(text));
    let told = told.iter().filter_map(Open::read).enumerate();
    let said = told.filter_map(|(nth, told)| {
        let key = format!("{seq}-{nth}");
        Some(match told {
            GistTold::Asked(asked) => Spoken::Asked(Ask {
                is_kept_from_the_reader: asked.text == SAID_PRIVATELY,
                words: words(&key, called_off(&asked.text)),
                key,
                time: *time,
                by: match asked.by {
                    Principal::Account(number) => Some(number),
                    Principal::Root => None,
                },
                name: asked.name,
                at: asked.at,
                answered_at: asked.answered_at,
            }),
            GistTold::Posted {
                message,
                at,
                linked,
                text,
                ..
            } => Spoken::Posted(Post {
                words: words(&message, &text),
                key: message,
                time: *time,
                at,
                linked,
                is_the_end: false,
            }),
            GistTold::Ended { text, .. } => Spoken::Posted(Post {
                words: words(&key, &text?),
                key,
                time: *time,
                at: None,
                linked: Vec::new(),
                is_the_end: true,
            }),
            _ => return None,
        })
    });
    said.collect()
}

pub(crate) fn spoken<'a>(
    newest_first: impl DoubleEndedIterator<Item = &'a Moment>,
    held: Vec<Spoken>,
) -> Vec<Spoken> {
    let held = held.into_iter();
    let mut held: Held = held
        .map(|said| (said.key().to_owned(), said.words().clone()))
        .collect();
    let every = newest_first
        .rev()
        .flat_map(|moment| read_of(moment, &mut held));
    let every: Vec<Spoken> = every.collect();
    let mut told = Vec::with_capacity(every.len());
    for of_one_ask in every.chunk_by(|_, next| !next.is_an_ask()) {
        let ends = |said: &Spoken| matches!(said, Spoken::Posted(post) if post.is_the_end);
        let has_posted = of_one_ask
            .iter()
            .any(|said| !said.is_an_ask() && !ends(said));
        let last_end = of_one_ask.iter().rposition(ends).filter(|_| !has_posted);
        let stands = of_one_ask.iter().enumerate();
        let stands = stands.filter(|(at, said)| !ends(said) || Some(*at) == last_end);
        told.extend(stands.map(|(_, said)| said.clone()));
    }
    told
}

pub(crate) fn newest_ask(spoken: &[Spoken], is_a_person: impl Fn(u64) -> bool) -> Option<&Ask> {
    let asks = || {
        spoken.iter().rev().filter_map(|said| match said {
            Spoken::Asked(ask) => Some(ask),
            Spoken::Posted(_) => None,
        })
    };
    let a_persons = asks().find(|ask| ask.by.is_some_and(&is_a_person));
    a_persons.or_else(|| asks().next())
}

pub(crate) fn answer<'a>(spoken: &'a [Spoken], ask: &Ask) -> Option<&'a Post> {
    let after = spoken.iter().rev().filter(|said| said.time() >= ask.time);
    let mut posts = after.filter_map(|said| match said {
        Spoken::Posted(post) => Some(post),
        Spoken::Asked(_) => None,
    });
    posts.find(|post| !ask.is_owed() || ask.is_answered_by(post))
}

/// What gave a conversation its work: the thing it was asked at, or the words it was asked in a room
/// and who said them, or that person alone where the words are not told to the reader.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Given {
    At(String),
    Said { by: u64, words: Words },
    Privately { by: u64 },
}

impl Given {
    pub(crate) fn of(ask: &Ask) -> Option<Given> {
        let by = ask.by?;
        let at = ask.at.as_ref();
        let at_a_thing = at.filter(|spot| !is_a_room(&spot.resource));
        if let Some(label) = at_a_thing.and_then(|spot| spot.label.as_ref()) {
            return Some(Given::At(label.title.clone()));
        }
        if ask.is_kept_from_the_reader {
            return Some(Given::Privately { by });
        }
        let words = ask.words.clone();
        (!words.blocks.is_empty()).then_some(Given::Said { by, words })
    }

    pub(crate) fn title(&self, called: Called) -> String {
        match self {
            Given::At(title) => title.clone(),
            Given::Said { by, words } => {
                let said = Text::of(words, &Labels::default(), called.names);
                let said = first_words(&said.line(called.names));
                format!("{}: {}", called.name(*by), quoted(&said))
            }
            Given::Privately { by } => say!(by_in_private_conversation, by = called.name(*by)),
        }
    }
}
