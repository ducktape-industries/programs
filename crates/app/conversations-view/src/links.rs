//! The view's `duck://` links: a conversation or a message to open (`conversations_contract::link`), the
//! route the app hands back when one is opened, a room's own links read as its conversation, and
//! what a message's links show.
use std::collections::BTreeMap;
use std::ops::Range;

use conversations_contract::message::Attachment;
use conversations_contract::{Address, Block, Mark, SealedFile, Span};

use crate::Conversation;
use crate::programs::Programs;

/// The link to a message's file in Files. One a sealed message attaches is not there.
pub(crate) fn file_link(chain: &str, file: &Attachment) -> Option<String> {
    path_link(chain, &file.path).filter(|_| SealedFile::named_by(file).is_none())
}

pub(crate) fn path_link(chain: &str, path: &str) -> Option<String> {
    let tail: Vec<&str> = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    ducklink::mint(chain, ::files_contract::PROGRAM, &tail)
}

pub fn program_link(chain: &str, line: &crate::message::SystemLine) -> Option<String> {
    let is_programs_room = conversations_contract::namespace::is_of(&line.room, &line.namespace);
    if !is_programs_room {
        return None;
    }
    let (_, tail) = line.room.split_once(':')?;
    let path: Vec<&str> = tail.split(':').collect();
    ducklink::mint(chain, &line.program, &path)
}

pub fn conversation_link(chain: &str, at: &Address, seq: Option<u64>) -> Option<String> {
    let path = conversations_contract::link::path(at, seq);
    let tail: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::mint(chain, conversations_contract::PROGRAM, &tail)
}

pub(crate) fn message_link(chain: &str, place: &str, seq: u64) -> Option<String> {
    conversation_link(chain, &crate::place::address(place), Some(seq))
}

pub fn route_target(route: &str) -> Option<(String, u64)> {
    let path: Vec<&str> = route.split('/').collect();
    let (at, seq) = conversations_contract::link::of(&path)?;
    let seq = seq.or(at.thread()).unwrap_or(0);
    Some((crate::place::of_root_key(&at.root_key()), seq))
}

pub fn route_thread(route: &str) -> Option<u64> {
    let path: Vec<&str> = route.split('/').collect();
    conversations_contract::link::of(&path)?.0.thread()
}

pub fn link_target(chain: &str, programs: &Programs, url: &str) -> Option<(String, u64)> {
    let link = ducklink::Link::parse(url).ok()?;
    let tail: Vec<&str> = link.tail.iter().map(String::as_str).collect();
    if ducklink::mint(chain, &link.program, &tail).as_deref() != Some(url) {
        return None;
    }
    match programs.current_program(&link.program) {
        conversations_contract::PROGRAM => route_target(&link.tail.join("/")),
        chat if programs.keeps_rooms(chat) => room_target(chat, &tail),
        _ => None,
    }
}

pub(crate) fn each_link(blocks: &[Block], chain: &str, mut take: impl FnMut(&str, &str)) {
    use std::borrow::Cow;
    for block in conversations_contract::every_block(blocks) {
        let spans = match block {
            Block::Notice(notice) => Cow::Owned(crate::message::notice_spans(notice, chain)),
            Block::Citations(citations) => Cow::Owned(
                citations
                    .iter()
                    .enumerate()
                    .flat_map(|(at, citation)| crate::message::citation_spans(citation, at))
                    .collect(),
            ),
            _ => Cow::Borrowed(block.spans()),
        };
        for span in spans.iter() {
            if let Some(url) = span.marks.iter().find_map(|mark| match mark {
                Mark::Link(url) => Some(url),
                _ => None,
            }) {
                take(&span.text, url);
            }
        }
    }
}

pub(crate) fn into_program(chain: &str, programs: &Programs, owner: &str, url: &str) -> bool {
    let Ok(link) = ducklink::Link::parse(url) else {
        return false;
    };
    let local = chain.parse::<ducklink::ChainId>().ok() == Some(link.chain);
    local && !link.tail.is_empty() && programs.program(&link.program) == owner
}

/// Whether only a link's own program can say if it names a message: a link of another program on this network
/// that ends in a number after what it names.
pub(crate) fn may_name_a_message(chain: &str, programs: &Programs, url: &str) -> bool {
    let Ok(link) = ducklink::Link::parse(url) else {
        return false;
    };
    let program = programs.current_program(&link.program);
    let reads_here = program == conversations_contract::PROGRAM || programs.keeps_rooms(program);
    let is_here = chain
        .parse()
        .is_ok_and(|here: ducklink::ChainId| here == link.chain);
    let ends_in_a_number = match link.tail.as_slice() {
        [_, .., last] => last.parse::<u64>().is_ok(),
        _ => false,
    };
    is_here && !reads_here && ends_in_a_number
}

/// Whether a message's card can show what `url` names under it: the app frames no link in a view of the very
/// program that opens it, and this view opens conversations' own.
pub(crate) fn unfolds(programs: &Programs, url: &str) -> bool {
    let named = ducklink::Link::parse(url);
    !named.is_ok_and(|link| {
        programs.current_program(&link.program) == conversations_contract::PROGRAM
    })
}

fn room_target(chat: &str, tail: &[&str]) -> Option<(String, u64)> {
    if let Some((at, seq)) =
        conversations_contract::link::of_chat(conversations_contract::link::CHAT_AT, tail)
    {
        return Some((crate::place::of_root_key(&at.root_key()), seq));
    }
    let (channel, seq) = match tail {
        [channel] => (channel, 0),
        [channel, seq] => (channel, seq.parse().ok()?),
        _ => return None,
    };
    let at = Address::of(rooms_trait::room(chat, channel));
    Some((crate::place::of_address(&at), seq))
}

// What a message's links show: a quoted message's line as it reads now, a link the app labels by
// its title, and a `#word` naming one room its embedder named, linked to it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rooms {
    chain: String,
    names: Vec<(String, String)>,
    quotes: BTreeMap<(String, u64), Vec<Span>>,
    previews: BTreeMap<String, String>,
    programs: Programs,
}

impl Rooms {
    pub fn new(chain: &str) -> Self {
        Self {
            chain: chain.to_owned(),
            ..Self::default()
        }
    }

    pub(crate) fn with_names(mut self, names: Vec<(String, String)>) -> Self {
        self.names = names;
        self
    }

    pub(crate) fn with_quotes(mut self, quotes: BTreeMap<(String, u64), Vec<Span>>) -> Self {
        self.quotes = quotes;
        self
    }

    pub(crate) fn with_previews(mut self, previews: BTreeMap<String, String>) -> Self {
        self.previews = previews;
        self
    }

    pub(crate) fn with_programs(mut self, programs: Programs) -> Self {
        self.programs = programs;
        self
    }

    pub fn blocks(&self, blocks: Vec<Block>) -> Vec<Block> {
        blocks
            .into_iter()
            .map(|block| match block {
                Block::Paragraph(spans) => Block::Paragraph(self.spans(&spans)),
                Block::Details { summary, blocks } => Block::Details {
                    summary: self.spans(&summary),
                    blocks: self.blocks(blocks),
                },
                Block::Quote(spans) => {
                    let quote = Block::Quote(spans.clone());
                    let shown = quoted_reference(&self.chain, &self.programs, &quote)
                        .and_then(|(_, source)| self.quotes.get(&source))
                        .cloned();
                    Block::Quote(shown.unwrap_or_else(|| self.spans(&spans)))
                }
                block => block,
            })
            .collect()
    }

    fn spans(&self, spans: &[Span]) -> Vec<Span> {
        let mut out = Vec::new();
        for span in spans {
            let link = span.marks.iter().find_map(|mark| match mark {
                Mark::Link(url) => Some(url),
                _ => None,
            });
            match link {
                _ if span.marks.contains(&Mark::Code) => out.push(span.clone()),
                Some(url) => out.push(self.labelled(span, url)),
                None => self.tagged(span, &mut out),
            }
        }
        out
    }

    fn tagged(&self, span: &Span, out: &mut Vec<Span>) {
        let part = |range: Range<usize>, marks: Vec<Mark>| Span {
            text: span.text[range].to_owned(),
            marks,
        };
        let mut from = 0;
        for (range, word) in conversations_contract::tag_ranges(&span.text) {
            let Some(link) = self.named(word) else {
                continue;
            };
            if from < range.start {
                out.push(part(from..range.start, span.marks.clone()));
            }
            let mut marks = span.marks.clone();
            marks.push(Mark::Link(link.to_owned()));
            from = range.end;
            out.push(part(range, marks));
        }
        let rest = from == 0 || from < span.text.len();
        if rest {
            out.push(part(from..span.text.len(), span.marks.clone()));
        }
    }

    fn named(&self, word: &str) -> Option<&str> {
        let word = word.to_lowercase();
        let mut named = (self.names.iter()).filter(|(name, _)| name.to_lowercase() == word);
        let (_, link) = named.next()?;
        named.next().is_none().then_some(link.as_str())
    }

    fn labelled(&self, span: &Span, url: &str) -> Span {
        let named = (span.text == url).then(|| self.named_link(url)).flatten();
        Span {
            text: named.unwrap_or_else(|| span.text.clone()),
            marks: span.marks.clone(),
        }
    }

    fn named_link(&self, url: &str) -> Option<String> {
        let label = self.previews.get(url).cloned();
        label.or_else(|| {
            let here = self.chain.parse::<ducklink::ChainId>().ok()?;
            let link = ducklink::Link::parse(url).ok()?;
            (link.chain == here).then(|| view::labels::place(&self.chain, url))
        })
    }
}

impl Conversation {
    /// A pressed mention, an account's number, becomes the link to the account at whichever program
    /// keeps accounts here; any other link passes through. None before a chain or that program is known.
    pub(crate) fn pressed_link(&self, link: String) -> Option<String> {
        let Ok(account) = link.parse::<u64>() else {
            return Some(link);
        };
        let way = identity_role::link::account(account);
        let way: Vec<&str> = way.iter().map(String::as_str).collect();
        self.accounts_kept.mint(&self.session.chain_id, &way)
    }
}

pub(crate) fn notice_link(chain: &str, link: &str) -> Option<String> {
    match link.contains("://") {
        true => Some(link.to_owned()),
        false => ducklink::on_chain(chain, link),
    }
}

pub(crate) fn quoted_reference(
    chain: &str,
    programs: &Programs,
    block: &Block,
) -> Option<(String, (String, u64))> {
    let Block::Quote(spans) = block else {
        return None;
    };
    let [Span { text, marks }] = spans.as_slice() else {
        return None;
    };
    let [Mark::Link(link)] = marks.as_slice() else {
        return None;
    };
    if text != &*crate::words::QUOTE_MARK {
        return None;
    }
    let source = link_target(chain, programs, link).filter(|(_, seq)| *seq != 0)?;
    Some((link.clone(), source))
}

#[cfg(test)]
mod tests {
    use super::*;
    use conversations::view::Stored;

    const CHAIN: &str = "testnet#0a1b2c3d";

    #[test]
    fn a_tag_naming_one_room_the_embedder_named_links_to_it_and_any_other_stays_text() {
        let general = "duck://testnet-0a1b2c3d/chat/general".to_owned();
        let names = vec![
            ("General".to_owned(), general.clone()),
            (
                "dup".to_owned(),
                "duck://testnet-0a1b2c3d/chat/r1".to_owned(),
            ),
            (
                "Dup".to_owned(),
                "duck://testnet-0a1b2c3d/chat/r2".to_owned(),
            ),
        ];
        let rooms = Rooms::new(CHAIN).with_names(names);
        let blocks = rooms.blocks(conversations::parse_message(
            "see #general, #dup, #none `#general`",
        ));
        let Block::Paragraph(spans) = &blocks[0] else {
            panic!("one paragraph")
        };
        let drawn: Vec<(&str, Option<&str>)> = spans
            .iter()
            .map(|span| {
                let link = span.marks.iter().find_map(|mark| match mark {
                    Mark::Link(url) => Some(url.as_str()),
                    _ => None,
                });
                (span.text.as_str(), link)
            })
            .collect();
        assert_eq!(
            drawn,
            [
                ("see ", None),
                ("#general", Some(general.as_str())),
                (", #dup, #none ", None),
                ("#general", None),
            ]
        );
    }

    #[test]
    fn a_conversation_link_opens_its_place_at_its_message_or_its_thread() {
        let key = "ducktape-industries/pages page 7\0block:5";
        let at = Address::of_root_key(key).unwrap();
        let link = conversation_link(CHAIN, &at, Some(3)).unwrap();
        assert_eq!(
            link,
            "duck://testnet-0a1b2c3d/@ducktape-industries/conversations/%40ducktape-industries/pages/page/7/block%3A5/3"
        );
        let place = crate::place::of_root_key(key);
        let programs = Programs::testing();
        assert_eq!(
            link_target(CHAIN, &programs, &link),
            Some((place.clone(), 3))
        );
        let route = ducklink::Link::parse(&link).unwrap().tail.join("/");
        assert_eq!(route_target(&route), Some((place.clone(), 3)));
        let thread = crate::place::in_thread(&place, Some(9));
        let link = conversation_link(CHAIN, &thread, None).unwrap();
        assert_eq!(link_target(CHAIN, &programs, &link), Some((place, 9)));
        assert_eq!(link_target("other#00", &programs, &link), None);
    }

    #[test]
    fn a_chat_link_names_its_rooms_conversation() {
        let room = Address::of(::chat::room("general"));
        let place = crate::place::of_address(&room);
        let programs = Programs::testing();
        let message = ducklink::mint(CHAIN, ::chat::PROGRAM, &["general", "42"]).unwrap();
        assert_eq!(
            link_target(CHAIN, &programs, &message),
            Some((place.clone(), 42))
        );
        let former = ducklink::mint(CHAIN, "chat", &["general", "42"]).unwrap();
        assert_eq!(link_target(CHAIN, &programs, &former), None);
        let renamed = Programs {
            names: Stored::of(vec![(
                "chat".to_owned(),
                conversations::Name::Now(::chat::PROGRAM.to_owned()),
            )]),
            ..Programs::testing()
        };
        assert_eq!(
            link_target(CHAIN, &renamed, &former),
            Some((place.clone(), 42)),
            "a link minted under chat's former name names the same message"
        );
        let whole = ducklink::mint(CHAIN, ::chat::PROGRAM, &["general"]).unwrap();
        assert_eq!(link_target(CHAIN, &programs, &whole), Some((place, 0)));
        let key = "ducktape-industries/pages page 7\0block:5";
        let at = Address::of_root_key(key).unwrap();
        let path = ::chat::conversation_path(&at, 3);
        let tail: Vec<&str> = path.iter().map(String::as_str).collect();
        let link = ducklink::mint(CHAIN, ::chat::PROGRAM, &tail).unwrap();
        assert_eq!(
            link_target(CHAIN, &programs, &link),
            Some((crate::place::of_root_key(key), 3))
        );
    }

    #[test]
    fn links_keep_their_shapes() {
        let program_link = |program: &str, namespace: &str, room: &str| {
            let line = crate::message::system_line(program, namespace, "opened", room);
            program_link(CHAIN, &line)
        };
        const NOW: &str = "ducktape-industries/forge";
        assert_eq!(
            program_link("forge", "forge", "forge:web:3").as_deref(),
            Some("duck://testnet-0a1b2c3d/forge/web/3")
        );
        assert_eq!(
            program_link(NOW, NOW, "ducktape-industries-forge:web:3").as_deref(),
            Some("duck://testnet-0a1b2c3d/@ducktape-industries/forge/web/3")
        );
        assert_eq!(
            program_link(NOW, "forge", "forge:web:3").as_deref(),
            Some("duck://testnet-0a1b2c3d/@ducktape-industries/forge/web/3"),
            "a renamed program's room, opened under the name it is kept under"
        );
        assert_eq!(program_link("forge", "forge", "general"), None);
        assert_eq!(program_link("chat", "chat", "forge:web:3"), None);
        let programs = Programs::testing();
        let link = programs.room_link(CHAIN, "dm-7-14").unwrap();
        assert_eq!(
            link,
            "duck://testnet-0a1b2c3d/@ducktape-industries/chat/dm-7-14"
        );
        let room = Address::of(::chat::room("dm-7-14"));
        assert_eq!(
            link_target(CHAIN, &programs, &link),
            Some((crate::place::of_address(&room), 0))
        );
        assert_eq!(programs.room_link("", "dm-7-14"), None);
    }

    #[test]
    fn a_notice_link_takes_the_sessions_chain_or_stands_whole() {
        assert_eq!(
            notice_link(CHAIN, "forge/programs/213").as_deref(),
            Some("duck://testnet-0a1b2c3d/forge/programs/213")
        );
        assert_eq!(notice_link("", "forge/programs/213"), None);
        assert_eq!(
            notice_link(CHAIN, "https://pods.example/builds-1").as_deref(),
            Some("https://pods.example/builds-1")
        );
        assert_eq!(notice_link(CHAIN, "forge:x/1"), None);
    }
}
