//! What a message is named by wherever it is drawn: its room, its thread and a quote of it. A screen
//! settled in one is settled in them all.

pub(crate) fn message_key(message_id: &str) -> String {
    format!("chat-message-{message_id}")
}
