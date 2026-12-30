//! What a view reads off quickchat: the number an open returned, and the quickchat a message was
//! posted in.
use crate::{QUICKCHAT, QuickchatId};

pub fn opened(output: &[u8]) -> Option<QuickchatId> {
    abi::decode(output).ok()
}

pub fn of_conversation(runs_as: &str, resource: &resource_trait::Resource) -> Option<QuickchatId> {
    let ours = (resource.program == runs_as) & (resource.kind == QUICKCHAT);
    ours.then(|| resource.id.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PROGRAM;

    #[test]
    fn an_open_returns_its_number_and_a_message_names_its_quickchat() {
        assert_eq!(opened(&abi::encode(&9u64)), Some(9));
        assert_eq!(opened(b"x"), None);
        let here = crate::resource(PROGRAM, 7);
        assert_eq!(of_conversation(PROGRAM, &here), Some(7));
        let room = resource_trait::Resource::new("chat", "room", "7");
        assert_eq!(of_conversation(PROGRAM, &room), None);
    }

    #[test]
    fn a_message_names_its_quickchat_by_the_id_the_network_runs_it_under() {
        let here = crate::resource("quick", 7);
        assert_eq!(of_conversation("quick", &here), Some(7));
        assert_eq!(of_conversation(PROGRAM, &here), None);
    }
}
