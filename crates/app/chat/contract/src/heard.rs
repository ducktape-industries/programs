//! A line a room shows of what another program announced: chat posts it, and its id says which
//! program's account the news is from, so a reader shows it as that program's.
use crate::AccountNumber;
use conversations_contract::namespace;

pub const HEARD: &str = "heard";

/// The id of a room's line of activity `n`, from the program whose account is `from`. `chat` is the
/// id chat's messages are kept under.
pub fn heard_id(chat: &str, from: AccountNumber, n: u64, room: &str) -> String {
    namespace::id(chat, &format!("{HEARD}:{from}:{n}:{room}"))
}

/// The account of the program whose news a line of chat's tells, or none where it tells none.
pub fn heard_from(chat: &str, message_id: &str) -> Option<AccountNumber> {
    let named = message_id.strip_prefix(&namespace::id(chat, HEARD))?;
    let (from, _) = named.strip_prefix(':')?.split_once(':')?;
    from.parse().ok()
}

#[test]
fn a_line_says_whose_news_it_tells() {
    let id = heard_id("ducktape-industries/chat", 41, 7, "open-days");
    assert_eq!(heard_from("ducktape-industries/chat", &id), Some(41));
    assert_eq!(heard_from("ducktape-industries/voice", &id), None);
    let joined = namespace::id("ducktape-industries/chat", "joined:heard:41:7");
    assert_eq!(heard_from("ducktape-industries/chat", &joined), None);
}
