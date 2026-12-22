use crate::QuickchatId;

pub fn newest_first(quickchat: QuickchatId) -> QuickchatId {
    QuickchatId::MAX - quickchat
}
