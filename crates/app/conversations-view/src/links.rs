//! The view's `duck://` links: a conversation or a message to open (`conversations::link`), the
//! route the app hands back when one is opened, chat's links read as the room's conversation, and
//! what a message's links show.
use std::collections::BTreeMap;

use conversations::{Address, Block, Mark, Span};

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

/// `duck://<chain>/<calls>/<agent>/chat/<channel>`: where the program an
/// agent's script calls shows its work in a room, by the place it keeps it
/// under (`chat/<channel>`), the channel percent-encoded like any segment.
/// None without a chain.
pub fn work_record(chain: &str, calls: &str, agent: u64, channel: &str) -> Option<String> {
    let agent = agent.to_string();
    ducklink::mint(chain, calls, &[&agent, ::chat::PROGRAM, channel])
}

/// `duck://explorer/block/<height>`: the host's short link to a view on
/// this connection, Explorer at that block.
pub fn block_link(height: u64) -> String {
    format!("duck://explorer/block/{height}")
}

pub fn conversation_link(chain: &str, at: &Address, seq: Option<u64>) -> Option<String> {
    let path = conversations::link::path(at, seq);
    let tail: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::mint(chain, conversations::PROGRAM, &tail)
}

pub(crate) fn message_link(chain: &str, place: &str, seq: u64) -> Option<String> {
    conversation_link(chain, &crate::place::address(place), Some(seq))
}

pub fn route_target(route: &str) -> Option<(String, u64)> {
    let path: Vec<&str> = route.split('/').collect();
    let (at, seq) = conversations::link::of(&path)?;
    let seq = seq.or(at.thread()).unwrap_or(0);
    Some((crate::place::of_root_key(&at.root_key()), seq))
}

pub fn link_target(chain: &str, url: &str) -> Option<(String, u64)> {
    let link = ducklink::Link::parse(url).ok()?;
    let tail: Vec<&str> = link.tail.iter().map(String::as_str).collect();
    if ducklink::mint(chain, &link.program, &tail).as_deref() != Some(url) {
        return None;
    }
    match link.program.as_str() {
        conversations::PROGRAM => route_target(&link.tail.join("/")),
        ::chat::PROGRAM => chat_target(&tail),
        _ => None,
    }
}

fn chat_target(tail: &[&str]) -> Option<(String, u64)> {
    if let Some((at, seq)) = conversations::link::of_chat(conversations::link::CHAT_AT, tail) {
        return Some((crate::place::of_root_key(&at.root_key()), seq));
    }
    let (channel, seq) = match tail {
        [channel] => (channel, 0),
        [channel, seq] => (channel, seq.parse().ok()?),
        _ => return None,
    };
    let at = Address::of(::chat::room(channel));
    Some((crate::place::of_address(&at), seq))
}

// What a message's links show: a quoted message's line as it reads now, and a link the app
// labels by its title.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rooms {
    chain: String,
    quotes: BTreeMap<(String, u64), Vec<Span>>,
    previews: BTreeMap<String, String>,
}

impl Rooms {
    pub fn new(chain: &str) -> Self {
        Self {
            chain: chain.to_owned(),
            ..Self::default()
        }
    }

    pub(crate) fn with_quotes(mut self, quotes: BTreeMap<(String, u64), Vec<Span>>) -> Self {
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
                        .and_then(|(_, source)| self.quotes.get(&source))
                        .cloned();
                    Block::Quote(shown.unwrap_or_else(|| self.spans(&spans)))
                }
                block => block,
            })
            .collect()
    }

    fn spans(&self, spans: &[Span]) -> Vec<Span> {
        spans
            .iter()
            .map(|span| {
                let link = span.marks.iter().find_map(|mark| match mark {
                    Mark::Link(url) => Some(url),
                    _ => None,
                });
                match link {
                    _ if span.marks.contains(&Mark::Code) => span.clone(),
                    Some(url) => self.labelled(span, url),
                    None => span.clone(),
                }
            })
            .collect()
    }

    fn labelled(&self, span: &Span, url: &str) -> Span {
        match self.previews.get(url).filter(|_| span.text == url) {
            Some(label) => Span {
                text: label.clone(),
                marks: span.marks.clone(),
            },
            None => span.clone(),
        }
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
    match link.contains("://") {
        true => Some(link.to_owned()),
        false => ducklink::on_chain(chain, link),
    }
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
    let source = link_target(chain, link).filter(|(_, seq)| *seq != 0)?;
    Some((link.clone(), source))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAIN: &str = "testnet#0a1b2c3d";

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
        assert_eq!(link_target(CHAIN, &link), Some((place.clone(), 3)));
        let route = ducklink::Link::parse(&link).unwrap().tail.join("/");
        assert_eq!(route_target(&route), Some((place.clone(), 3)));
        let thread = crate::place::in_thread(&place, Some(9));
        let link = conversation_link(CHAIN, &thread, None).unwrap();
        assert_eq!(link_target(CHAIN, &link), Some((place, 9)));
        assert_eq!(link_target("other#00", &link), None);
    }

    #[test]
    fn a_chat_link_names_its_rooms_conversation() {
        let room = Address::of(::chat::room("general"));
        let place = crate::place::of_address(&room);
        let message = ducklink::mint(CHAIN, ::chat::PROGRAM, &["general", "42"]).unwrap();
        assert_eq!(link_target(CHAIN, &message), Some((place.clone(), 42)));
        let whole = ducklink::mint(CHAIN, ::chat::PROGRAM, &["general"]).unwrap();
        assert_eq!(link_target(CHAIN, &whole), Some((place, 0)));
        let key = "ducktape-industries/pages page 7\0block:5";
        let at = Address::of_root_key(key).unwrap();
        let path = ::chat::conversation_path(&at, 3);
        let tail: Vec<&str> = path.iter().map(String::as_str).collect();
        let link = ducklink::mint(CHAIN, ::chat::PROGRAM, &tail).unwrap();
        assert_eq!(
            link_target(CHAIN, &link),
            Some((crate::place::of_root_key(key), 3))
        );
    }

    #[test]
    fn links_keep_their_shapes() {
        assert_eq!(
            pressed_link("7".into(), CHAIN).as_deref(),
            Some("duck://testnet-0a1b2c3d/identity/7")
        );
        assert_eq!(pressed_link("7".into(), ""), None);
        assert_eq!(
            program_link(CHAIN, "forge", "forge:web:3").as_deref(),
            Some("duck://testnet-0a1b2c3d/forge/web/3")
        );
        assert_eq!(
            program_link(
                CHAIN,
                "ducktape-industries/forge",
                "ducktape-industries-forge:web:3"
            )
            .as_deref(),
            Some("duck://testnet-0a1b2c3d/@ducktape-industries/forge/web/3")
        );
        assert_eq!(program_link(CHAIN, "forge", "general"), None);
        assert_eq!(program_link(CHAIN, "chat", "forge:web:3"), None);
        assert_eq!(
            work_record(CHAIN, "harness", 12, "general").as_deref(),
            Some("duck://testnet-0a1b2c3d/harness/12/chat/general")
        );
        let link = work_record(CHAIN, "harness", 12, "forge:web:3").unwrap();
        assert_eq!(
            link,
            "duck://testnet-0a1b2c3d/harness/12/chat/forge%3Aweb%3A3"
        );
        assert_eq!(
            ducklink::Link::parse(&link).unwrap().tail,
            ["12", "chat", "forge:web:3"]
        );
        assert_eq!(work_record("", "harness", 12, "general"), None);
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
