//! Chat's `duck://` links: a room or a message to open, the route the app
//! hands back when one is opened, and the rooms a message names.
use std::collections::BTreeMap;
use std::ops::Range;

use conversations::{Block, Mark, Span};

/// `duck://<chain>/chat/<channel>[/<seq>]`: chat's own tail, the channel
/// percent-encoded by `ducklink` like any segment (`forge:web:3` →
/// `forge%3Aweb%3A3`); none without a chain.
pub fn channel_link(chain: &str, channel: &str, seq: Option<u64>) -> Option<String> {
    let seq = seq.map(|seq| seq.to_string());
    let mut tail = vec![channel];
    tail.extend(seq.as_deref());
    ducklink::mint(chain, ::chat::PROGRAM, &tail)
}

/// [`channel_link`] for many rooms of one chain: the chain read once.
pub(crate) fn channel_links(chain: &str) -> Option<impl Fn(&str) -> Option<String>> {
    let minted = ducklink::minter(chain, ::chat::PROGRAM)?;
    Some(move |channel: &str| minted(&[channel]))
}

pub(crate) fn file_link(chain: &str, path: &str) -> Option<String> {
    let tail: Vec<&str> = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    ducklink::mint(chain, ::files::PROGRAM, &tail)
}

pub fn program_link(chain: &str, program: &str, channel: &str) -> Option<String> {
    let is_programs_room = ::chat::namespace::is_of(channel, program);
    if !is_programs_room {
        return None;
    }
    let (_, tail) = channel.split_once(':')?;
    let path: Vec<&str> = tail.split(':').collect();
    ducklink::mint(chain, program, &path)
}

/// `duck://explorer/block/<height>`: the host's short link to a view on
/// this connection, Explorer at that block.
pub fn block_link(height: u64) -> String {
    format!("duck://explorer/block/{height}")
}

pub fn route_target(route: &str) -> Option<(String, u64)> {
    let path: Vec<&str> = route.split('/').collect();
    if let Some((at, seq)) = conversations::link::of_chat(conversations::link::CHAT_AT, &path) {
        return Some((crate::place::of_root_key(&at.root_key()), seq));
    }
    let taken = view::wire::manifest::Taken::of_taken(route, ::chat::ROOM)?;
    let seq = taken.seq.unwrap_or(0);
    if taken.anchor.is_empty() {
        return Some((taken.id, seq));
    }
    let anchor = (taken.anchor.iter())
        .map(|(kind, id)| conversations::Part::new(kind, id))
        .collect();
    let at = conversations::Address::at(::chat::room(&taken.id), anchor);
    Some((::chat::place(&at), seq))
}

/// A route the host handed: the place it opens, the seq it lands on, and whether a frame embeds it.
pub struct Opened {
    pub place: String,
    pub seq: u64,
    pub framed: bool,
}

pub fn opened(route: &str) -> Option<Opened> {
    let path: Vec<&str> = route.split('/').collect();
    let embedded = conversations::link::of_chat(conversations::link::CHAT_EMBEDDED, &path);
    if let Some((at, seq)) = embedded {
        let place = crate::place::of_root_key(&at.root_key());
        return Some(Opened {
            place,
            seq,
            framed: true,
        });
    }
    let (place, seq) = route_target(route)?;
    Some(Opened {
        place,
        seq,
        framed: false,
    })
}

pub fn place_link(chain: &str, at: &conversations::Address, seq: u64) -> Option<String> {
    let path = ::chat::conversation_path(at, seq);
    let tail: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::mint(chain, ::chat::PROGRAM, &tail)
}

pub fn room_route(chain: &str, url: &str) -> Option<(String, u64)> {
    let link = ducklink::Link::parse(url).ok()?;
    let tail: Vec<&str> = link.tail.iter().map(String::as_str).collect();
    if ducklink::mint(chain, ::chat::PROGRAM, &tail).as_deref() != Some(url) {
        return None;
    }
    route_target(&link.tail.join("/"))
}

// The rooms a message names, read against the reader's list on this chain
// (by id, each one's name): a link to one shows its name now, and a `#word`
// that is exactly one room's name links to it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rooms {
    chain: String,
    names: BTreeMap<String, String>,
    quotes: BTreeMap<String, Vec<Span>>,
    previews: BTreeMap<String, String>,
}

impl Rooms {
    pub fn new(chain: &str, rooms: impl IntoIterator<Item = (String, String)>) -> Self {
        Self {
            chain: chain.to_owned(),
            quotes: BTreeMap::new(),
            previews: BTreeMap::new(),
            names: rooms.into_iter().collect(),
        }
    }

    pub(crate) fn name(&self, id: &str) -> Option<&str> {
        self.names.get(id).map(String::as_str)
    }

    pub(crate) fn with_quotes(mut self, quotes: BTreeMap<String, Vec<Span>>) -> Self {
        self.quotes = quotes;
        self
    }

    pub(crate) fn with_previews(mut self, previews: BTreeMap<String, String>) -> Self {
        self.previews = previews;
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
                    let shown = quoted_reference(&self.chain, &Block::Quote(spans.clone()))
                        .and_then(|(link, _)| self.quotes.get(&link))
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

    fn labelled(&self, span: &Span, url: &str) -> Span {
        let preview = self.previews.get(url).filter(|_| span.text == url);
        if let Some(label) = preview {
            return Span {
                text: label.clone(),
                marks: span.marks.clone(),
            };
        }
        let name = room_route(&self.chain, url)
            .filter(|(_, seq)| *seq == 0)
            .and_then(|(room, _)| self.names.get(&room));
        match name {
            Some(name) => Span {
                text: format!("#{name}"),
                marks: span.marks.clone(),
            },
            None => span.clone(),
        }
    }

    fn tagged(&self, span: &Span, out: &mut Vec<Span>) {
        let part = |range: Range<usize>, marks: Vec<Mark>| Span {
            text: span.text[range].to_owned(),
            marks,
        };
        let mut from = 0;
        for (range, word) in conversations::tag_ranges(&span.text) {
            let link = self
                .named(word)
                .and_then(|room| channel_link(&self.chain, room, None));
            let Some(link) = link else {
                continue;
            };
            if from < range.start {
                out.push(part(from..range.start, span.marks.clone()));
            }
            let mut marks = span.marks.clone();
            marks.push(Mark::Link(link));
            from = range.end;
            out.push(part(range, marks));
        }
        if from == 0 || from < span.text.len() {
            out.push(part(from..span.text.len(), span.marks.clone()));
        }
    }

    fn named(&self, word: &str) -> Option<&str> {
        let word = word.to_lowercase();
        let mut named = self
            .names
            .iter()
            .filter(|(_, name)| name.to_lowercase() == word);
        let (room, _) = named.next()?;
        named.next().is_none().then_some(room.as_str())
    }
}

/// A pressed mention (an account number) becomes `duck://<chain>/identity/<n>`,
/// the link the app opens; any other link is already one and passes through.
/// None when no link can be minted (no chain yet).
pub fn pressed_link(link: String, chain: &str) -> Option<String> {
    match link.parse::<u64>() {
        Ok(account) => ducklink::mint(chain, identity::PROGRAM, &[&account.to_string()]),
        Err(_) => Some(link),
    }
}

pub(crate) fn notice_link(chain: &str, link: &str) -> Option<String> {
    let link = match link.contains("://") {
        true => link.to_owned(),
        false => ducklink::on_chain(chain, link)?,
    };
    Some(conversation_in_chat(chain, &link).unwrap_or(link))
}

fn conversation_in_chat(chain: &str, link: &str) -> Option<String> {
    let parsed = ducklink::Link::parse(link).ok()?;
    if parsed.program != conversations::PROGRAM {
        return None;
    }
    let tail: Vec<&str> = parsed.tail.iter().map(String::as_str).collect();
    let (at, seq) = conversations::link::of(&tail)?;
    let path = ::chat::conversation_path(&at, seq?);
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::mint(chain, ::chat::PROGRAM, &path)
}

pub(crate) fn quoted_reference(chain: &str, block: &Block) -> Option<(String, (String, u64))> {
    let Block::Quote(spans) = block else {
        return None;
    };
    let [Span { text, marks }] = spans.as_slice() else {
        return None;
    };
    let [Mark::Link(link)] = marks.as_slice() else {
        return None;
    };
    if text != "Quoted message" {
        return None;
    }
    let source = room_route(chain, link).filter(|(_, seq)| *seq != 0)?;
    Some((link.clone(), source))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notice_linking_a_conversations_message_opens_its_place_in_chat() {
        let chain = "duckpond-725bcad1";
        let at = conversations::Address::at(
            conversations::Resource::new("ducktape-industries/pages", "page", "7"),
            vec![conversations::Part::new("block", "5")],
        );
        let path = conversations::link::path(&at, Some(3));
        let segments: Vec<&str> = path.iter().map(String::as_str).collect();
        let link = ducklink::path(conversations::PROGRAM, &segments).expect("a message's link");
        let in_chat = ::chat::conversation_path(&at, 3);
        let in_chat: Vec<&str> = in_chat.iter().map(String::as_str).collect();
        let opened = ducklink::mint(chain, ::chat::PROGRAM, &in_chat);
        assert!(opened.is_some());
        assert_eq!(notice_link(chain, &link), opened);
        let elsewhere = "forge/programs/12";
        assert_eq!(
            notice_link(chain, elsewhere),
            ducklink::on_chain(chain, elsewhere)
        );
    }

    #[test]
    fn a_place_route_names_its_root_key_and_seq_and_a_room_called_at_stays_a_room() {
        let key = "ducktape-industries/pages page 7\0block:5";
        let route = "at/@ducktape-industries/pages/page/7/block:5/3";
        assert_eq!(
            route_target(route),
            Some((crate::place::of_root_key(key), 3))
        );
        let unspaced = "at/forge/change/12/3";
        assert_eq!(
            route_target(unspaced),
            Some((crate::place::of_root_key("forge change 12"), 3))
        );
        assert_eq!(route_target("at/12"), Some(("at".to_owned(), 12)));
        assert_eq!(route_target("at"), Some(("at".to_owned(), 0)));
        let at = conversations::Address::of_root_key(key).unwrap();
        let link = place_link("testnet#0a1b2c3d", &at, 3).unwrap();
        assert_eq!(
            room_route("testnet#0a1b2c3d", &link),
            Some((crate::place::of_root_key(key), 3))
        );
    }

    #[test]
    fn an_embedded_route_opens_its_place_framed_and_its_chat_link_unframed() {
        let key = "ducktape-industries/pages page 7\0block:5";
        let at = conversations::Address::of_root_key(key).unwrap();
        let embedded = ::chat::embedded_path(&at, 3).join("/");
        let in_chat = ::chat::conversation_path(&at, 3).join("/");
        assert_eq!(
            embedded,
            "embed/@ducktape-industries/pages/page/7/block:5/3"
        );
        let framed = opened(&embedded).unwrap();
        assert_eq!(framed.place, crate::place::of_root_key(key));
        assert_eq!((framed.seq, framed.framed), (3, true));
        let unframed = opened(&in_chat).unwrap();
        assert_eq!(unframed.place, crate::place::of_root_key(key));
        assert_eq!((unframed.seq, unframed.framed), (3, false));
        let room = opened("embed/12").unwrap();
        assert_eq!(
            (room.place.as_str(), room.seq, room.framed),
            ("embed", 12, false)
        );
        let embedded: Vec<&str> = embedded.split('/').collect();
        assert!(conversations::link::of_chat(conversations::link::CHAT_AT, &embedded).is_none());
    }

    #[test]
    fn links_keep_their_shapes() {
        assert_eq!(
            channel_link("testnet#0a1b2c3d", "general", Some(42)).as_deref(),
            Some("duck://testnet-0a1b2c3d/chat/general/42")
        );
        assert_eq!(channel_link("", "general", None), None);
        assert_eq!(
            pressed_link("7".into(), "testnet#0a1b2c3d").as_deref(),
            Some("duck://testnet-0a1b2c3d/identity/7")
        );
        assert_eq!(pressed_link("7".into(), ""), None);
        assert_eq!(
            program_link("testnet#0a1b2c3d", "forge", "forge:web:3").as_deref(),
            Some("duck://testnet-0a1b2c3d/forge/web/3")
        );
        assert_eq!(
            program_link(
                "testnet#0a1b2c3d",
                "ducktape-industries/forge",
                "ducktape-industries-forge:web:3"
            )
            .as_deref(),
            Some("duck://testnet-0a1b2c3d/@ducktape-industries/forge/web/3")
        );
        assert_eq!(program_link("testnet#0a1b2c3d", "forge", "general"), None);
        assert_eq!(
            program_link("testnet#0a1b2c3d", "chat", "forge:web:3"),
            None
        );
    }

    #[test]
    fn rooms_name_their_links_and_link_their_names() {
        let chain = "testnet#0a1b2c3d";
        let listed = [
            ("general", "General"),
            ("r1", "dup"),
            ("r2", "Dup"),
            ("forge:web:3", "Review web#3"),
        ];
        let rooms = Rooms::new(chain, listed.map(|(id, name)| (id.into(), name.into())));
        let general = channel_link(chain, "general", None).unwrap();
        let message = channel_link(chain, "general", Some(4)).unwrap();
        assert_eq!(room_route(chain, &message), Some(("general".into(), 4)));
        assert_eq!(room_route("other#00", &general), None);
        let text =
            format!("[#old]({general}) and #General, #dup, #none `#general` [#x]({message})");
        let blocks = rooms.blocks(conversations::parse_message(&text));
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
                ("#General", Some(general.as_str())),
                (" and ", None),
                ("#General", Some(general.as_str())),
                (", #dup, #none ", None),
                ("#general", None),
                (" ", None),
                ("#x", Some(message.as_str())),
            ]
        );
    }

    #[test]
    fn a_channel_link_round_trips_through_the_apps_route() {
        let long = format!("forge:{}:{}", "r".repeat(37), u64::MAX);
        for channel in [
            "general",
            "dm-3-5",
            "forge:big-history:3",
            "forge:my.lib:12",
            "a.2E",
            "보고서 #1",
            "50% off?",
            long.as_str(),
        ] {
            let link = channel_link("testnet#0a1b2c3d", channel, Some(42)).unwrap();
            let route = ducklink::Link::parse(&link).unwrap().tail.join("/");
            assert_eq!(route_target(&route), Some((channel.to_owned(), 42)));
        }
        assert_eq!(
            channel_link("testnet#0a1b2c3d", "forge:web:3", None).as_deref(),
            Some("duck://testnet-0a1b2c3d/chat/forge%3Aweb%3A3")
        );
        assert_eq!(route_target("design"), Some(("design".into(), 0)));
        assert_eq!(
            route_target("forge:web:3/7"),
            Some(("forge:web:3".into(), 7))
        );
    }

    #[test]
    fn a_taken_route_opens_its_room_or_its_anchored_place_at_its_message() {
        let route = |anchor: Vec<(String, String)>, seq: Option<u64>| {
            let id = "forge:web:3".to_owned();
            view::wire::manifest::Taken { id, anchor, seq }.route()
        };
        let room = "forge:web:3".to_owned();
        assert_eq!(
            route_target(&route(Vec::new(), Some(9))),
            Some((room.clone(), 9))
        );
        assert_eq!(route_target(&route(Vec::new(), None)), Some((room, 0)));
        let message = conversations::address::MESSAGE;
        let at = conversations::Address::at(
            ::chat::room("forge:web:3"),
            vec![conversations::Part::new(message, "7")],
        );
        let thread = vec![(message.to_owned(), "7".to_owned())];
        assert_eq!(
            route_target(&route(thread, Some(9))),
            Some((::chat::place(&at), 9))
        );
        assert_eq!(route_target("forge:web:3/x"), None);
        let marked = |anchor: Vec<(String, String)>, seq: Option<u64>| {
            let id = "forge:web:3".to_owned();
            view::wire::manifest::Taken { id, anchor, seq }.marked_route(::chat::ROOM)
        };
        let room = ("forge:web:3".to_owned(), 9);
        assert_eq!(route_target(&marked(Vec::new(), Some(9))), Some(room));
        let thread = vec![(message.to_owned(), "7".to_owned())];
        assert_eq!(
            route_target(&marked(thread, Some(9))),
            Some((::chat::place(&at), 9))
        );
        assert_eq!(
            <crate::Chat as view::View>::TAKES,
            [view::wire::manifest::taken_type(
                ::chat::PROGRAM,
                ::chat::ROOM
            )]
        );
    }

    #[test]
    fn a_notice_link_takes_the_sessions_chain_or_stands_whole() {
        let chain = "testnet#0a1b2c3d";
        assert_eq!(
            notice_link(chain, "forge/programs/213").as_deref(),
            Some("duck://testnet-0a1b2c3d/forge/programs/213")
        );
        assert_eq!(notice_link("", "forge/programs/213"), None);
        assert_eq!(
            notice_link(chain, "https://pods.example/builds-1").as_deref(),
            Some("https://pods.example/builds-1")
        );
        assert_eq!(notice_link(chain, "forge:x/1"), None);
    }
}
