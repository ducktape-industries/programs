//! A post call's input as it arrives: where it posts, once it says so, and its text so far. The
//! input is JSON cut anywhere, and each step reads only what was added since the last.
use resource_trait::{Address, Part, Resource};
use serde::Deserialize;

use crate::Place;

/// The tool an agent posts with.
pub const POST: &str = "post";

pub fn posts(tool: &str) -> bool {
    tool == POST
}

/// Whether the turn that makes this call ends with it, which a post alone says. One from before posts
/// said so says neither.
pub fn ends_turn(tool: &str, input: &serde_json::Value) -> Option<bool> {
    let said = posts(tool).then(|| input.get("ends_turn")).flatten()?;
    said.as_bool()
}

/// The id of the message a post call becomes.
pub fn message_id(conversation: u64, call: &str) -> String {
    format!("harness-{conversation}-{call}")
}

/// The conversation and the call whose post becomes this message.
pub fn call_of(message_id: &str) -> Option<(u64, &str)> {
    let (conversation, call) = message_id.strip_prefix("harness-")?.split_once('-')?;
    Some((conversation.parse().ok()?, call))
}

pub fn posting(tool: &str, input: &str) -> Option<(Place, String)> {
    let post = PostInput::of(posts(tool).then_some(input)?);
    let place = post.place()?;
    Some((place, post.text().to_owned()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Unsaid,
    At(Place),
    Nowhere,
}

#[derive(Deserialize)]
pub struct At {
    resource: Resource,
    #[serde(default)]
    anchor: Vec<Part>,
}

impl At {
    pub fn address(self) -> Address {
        Address::at(self.resource, self.anchor)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Escape {
    from: usize,
    left: Option<u8>,
}

/// The characters of the escape that makes the second half of a pair, such as `\udd86`.
const PAIRED: u8 = 6;

/// `value` is where the root field's open value began, and `said` how far the text is read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostInput {
    read: usize,
    depth: usize,
    is_quoted: bool,
    escape: Option<Escape>,
    key: Option<String>,
    value: Option<usize>,
    at: Option<Option<Address>>,
    reply_to: Option<u64>,
    text: Option<String>,
    said: usize,
}

impl PostInput {
    pub fn of(input: &str) -> PostInput {
        let mut post = PostInput::default();
        post.read(input);
        post
    }

    /// Reads on in the input, which begins with all that was read before.
    pub fn read(&mut self, input: &str) {
        let Some(added) = input.get(self.read..) else {
            return;
        };
        for (at, c) in added.char_indices() {
            self.step(input, self.read + at, c);
        }
        self.read = input.len();
        if self.is_saying() {
            let whole = self.escape.map_or(input.len(), |escape| escape.from);
            self.say(&input[self.said..whole]);
        }
    }

    /// A post without a `reply_to` goes to the place's foot, which is known once its text begins.
    pub fn destination(&self) -> Destination {
        let has_begun = self.text.is_some();
        let at = match &self.at {
            Some(Some(at)) => at,
            None if !has_begun => return Destination::Unsaid,
            Some(None) | None => return Destination::Nowhere,
        };
        match self.reply_to.is_some() || has_begun {
            true => Destination::At(Place::of(at.clone(), self.reply_to)),
            false => Destination::Unsaid,
        }
    }

    pub fn place(&self) -> Option<Place> {
        match self.destination() {
            Destination::At(place) => Some(place),
            Destination::Unsaid | Destination::Nowhere => None,
        }
    }

    pub fn text(&self) -> &str {
        self.text.as_deref().unwrap_or_default()
    }

    fn step(&mut self, input: &str, at: usize, c: char) {
        if self.is_quoted {
            return self.in_quotes(input, at, c);
        }
        let in_root = self.depth == 1;
        match c {
            '"' => {
                self.is_quoted = true;
                if in_root {
                    self.opened(at);
                }
            }
            '{' | '[' => {
                if in_root {
                    self.opened(at);
                }
                self.depth += 1;
            }
            '}' | ']' => {
                if in_root {
                    self.closed(&input[..at]);
                }
                self.depth = self.depth.saturating_sub(1);
                if self.depth == 1 {
                    self.closed(&input[..=at]);
                }
            }
            ',' if in_root => {
                self.closed(&input[..at]);
                self.key = None;
            }
            ':' => {}
            c if c.is_whitespace() => {}
            _ if in_root => self.opened(at),
            _ => {}
        }
    }

    fn in_quotes(&mut self, input: &str, at: usize, c: char) {
        if let Some(escape) = self.escape {
            self.escape = escape.after(c, &input[escape.from..=at]);
            return;
        }
        match c {
            '\\' => {
                self.escape = Some(Escape {
                    from: at,
                    left: None,
                })
            }
            '"' => {
                if self.is_saying() {
                    self.say(&input[self.said..at]);
                }
                self.is_quoted = false;
                if self.depth == 1 {
                    self.closed(&input[..=at]);
                }
            }
            _ => {}
        }
    }

    fn opened(&mut self, at: usize) {
        if self.value.is_some() {
            return;
        }
        self.value = Some(at);
        if self.is_saying() {
            self.text = Some(String::new());
            self.said = at + 1;
        }
    }

    fn closed(&mut self, input: &str) {
        let Some(from) = self.value.take() else {
            return;
        };
        let value = &input[from..];
        match self.key.as_deref() {
            None => self.key = serde_json::from_str(value).ok(),
            Some("at") => {
                let at = serde_json::from_str::<At>(value);
                self.at = Some(at.ok().map(At::address));
            }
            Some("reply_to") => self.reply_to = serde_json::from_str(value).ok(),
            Some(_) => {}
        }
    }

    fn is_saying(&self) -> bool {
        let in_text = self.key.as_deref() == Some("text");
        let is_open = self.is_quoted && self.depth == 1;
        in_text && is_open
    }

    fn say(&mut self, raw: &str) {
        let said = serde_json::from_str::<String>(&format!("\"{raw}\""));
        if let (Some(text), Ok(said)) = (&mut self.text, said) {
            text.push_str(&said);
            self.said += raw.len();
        }
    }
}

impl Escape {
    fn after(self, c: char, so_far: &str) -> Option<Escape> {
        let left = match (self.left, c) {
            (None, 'u') => 4,
            (Some(1), _) if opens_a_pair(so_far) => PAIRED,
            (None, _) | (Some(1), _) => return None,
            (Some(left), _) => left - 1,
        };
        let left = Some(left);
        Some(Escape { left, ..self })
    }
}

fn opens_a_pair(escape: &str) -> bool {
    let code = escape.strip_prefix("\\u");
    let code = code.and_then(|hex| u32::from_str_radix(hex, 16).ok());
    code.is_some_and(|code| (0xd800..0xdc00).contains(&code))
}

#[cfg(test)]
mod tests;
