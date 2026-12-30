//! What stands in a room that nobody typed: that somebody joined it, and what another program announced.
//! Both are posted by the program that keeps the rooms, and a line's own id says which of the two it is,
//! so whoever draws a conversation shows it as what it says. `chat` is the name that program's messages
//! are kept under.
use abi::AccountNumber;
use messaging_trait::{Block, Mark, Principal};

/// What the notice of an account that joined a room is of.
pub const JOINED: &str = "joined";

pub const HEARD: &str = "heard";

fn id(chat: &str, name: &str) -> String {
    format!("{}:{name}", program::slug(chat))
}

/// Whether the message says that somebody joined, and who let them in where somebody did.
pub fn joined_by<'a>(
    chat: &str,
    message_id: &str,
    blocks: &'a [Block],
) -> Option<Option<&'a Principal>> {
    if !message_id.starts_with(&id(chat, "")) {
        return None;
    }
    let [Block::Notice(notice), added @ ..] = blocks else {
        return None;
    };
    if notice.kind != JOINED {
        return None;
    }
    let mut marks = (added.iter())
        .flat_map(Block::spans)
        .flat_map(|span| &span.marks);
    let by = marks.find_map(|mark| match mark {
        Mark::Mention(by) => Some(by),
        _ => None,
    });
    Some(by)
}

/// The id of a room's line of activity `n`, from the program whose account is `from`.
pub fn heard_id(chat: &str, from: AccountNumber, n: u64, room: &str) -> String {
    id(chat, &format!("{HEARD}:{from}:{n}:{room}"))
}

/// The account of the program whose news a line tells, or none where it tells none.
pub fn heard_from(chat: &str, message_id: &str) -> Option<AccountNumber> {
    let named = message_id.strip_prefix(&id(chat, HEARD))?;
    let (from, _) = named.strip_prefix(':')?.split_once(':')?;
    from.parse().ok()
}

#[test]
fn a_line_says_whose_news_it_tells() {
    let line = heard_id("ducktape-industries/chat", 41, 7, "open-days");
    assert_eq!(heard_from("ducktape-industries/chat", &line), Some(41));
    assert_eq!(heard_from("ducktape-industries/voice", &line), None);
    let joined = id("ducktape-industries/chat", "joined:heard:41:7");
    assert_eq!(heard_from("ducktape-industries/chat", &joined), None);
}
