use crate::QuickchatId;

pub const QUICKCHAT: &str = "quickchat";
pub const UNTITLED: &str = "New quickchat";

pub fn resource(program: &str, quickchat: QuickchatId) -> conversations_contract::Resource {
    conversations_contract::Resource::new(program, QUICKCHAT, &quickchat.to_string())
}
