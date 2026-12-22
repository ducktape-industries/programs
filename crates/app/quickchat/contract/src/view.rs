//! What a view reads off quickchat: the number an open returned, and the quickchat a message was
//! posted in.
use crate::{PROGRAM, QUICKCHAT, QuickchatId};

pub fn opened(output: &[u8]) -> Option<QuickchatId> {
    abi::decode(output).ok()
}

pub fn of_conversation(root_key: &str) -> Option<QuickchatId> {
    let resource = conversations_contract::Resource::of_key(root_key)?;
    let ours = (resource.program == PROGRAM) & (resource.kind == QUICKCHAT);
    ours.then(|| resource.id.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_open_returns_its_number_and_a_message_names_its_quickchat() {
        assert_eq!(opened(&abi::encode(&9u64)), Some(9));
        assert_eq!(opened(b"x"), None);
        let key = crate::resource(PROGRAM, 7).key();
        assert_eq!(of_conversation(&key), Some(7));
        let room = conversations::Resource::new("chat", "room", "7").key();
        assert_eq!(of_conversation(&room), None);
    }
}
