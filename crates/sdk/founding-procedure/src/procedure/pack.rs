//! What the pack offers a founder and seeds a new network with, baked in as the pack held it at
//! build: the programs to pick from, and the team with its prompts, rooms and tools.

include!(concat!(env!("OUT_DIR"), "/pack.rs"));

/// A program or view founding.toml founds and the catalog offers, with the roles founding.toml
/// gives it and the programs the catalog says it needs.
pub struct Offered {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub roles: &'static [&'static str],
    pub needs: &'static [&'static str],
}

/// The team a new network starts with, the room its first member greets in and the rooms it opens.
pub struct Onboarding {
    pub room: &'static str,
    pub rooms: &'static [&'static str],
    pub max_tokens: u32,
    pub members: &'static [Seeded],
    pub tools: &'static [(&'static str, &'static str)],
}

/// A member as the onboarding seeds it: its name, its prompt, its rooms and whether it keeps a
/// single conversation.
pub struct Seeded {
    pub name: &'static str,
    pub prompt: &'static str,
    pub listen: &'static [&'static str],
    pub single_conversation: bool,
}
