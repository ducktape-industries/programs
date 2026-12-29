use crate::QuickchatId;

pub const QUICKCHAT: &str = "quickchat";
pub const UNTITLED: &str = "New quickchat";

pub fn resource(program: &str, quickchat: QuickchatId) -> resource_trait::Resource {
    resource_trait::Resource::new(program, QUICKCHAT, &quickchat.to_string())
}
