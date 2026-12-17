//! The kinds of item the ownership program records, as the programs' owned tables claim them (a
//! test holds the two together), and what a person calls each.

// One kind of owned item: its name in ownership, the program that keeps it, and its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    pub name: &'static str,
    pub program: &'static str,
    pub label: &'static str,
}

const fn of(name: &'static str, program: &'static str, label: &'static str) -> Kind {
    Kind {
        name,
        program,
        label,
    }
}

const CHAT: &str = "ducktape-industries/chat";
const CONVERSATIONS: &str = "ducktape-industries/conversations";
const FORGE: &str = "ducktape-industries/forge";
const HARNESS: &str = "ducktape-industries/harness";
const EGRESS: &str = "ducktape-industries/egress";
const FILES: &str = "ducktape-industries/files";

pub static KINDS: [Kind; 10] = [
    of("chat.channel", CHAT, "Chat channels"),
    of("chat.message", CONVERSATIONS, "Chat messages"),
    of("forge.repo", FORGE, "Forge repositories"),
    of("forge.settings", FORGE, "Forge repository settings"),
    of("forge.change", FORGE, "Forge changes"),
    of("forge.review", FORGE, "Forge reviews"),
    of(
        "harness.agent-conversation",
        HARNESS,
        "Agents' conversations",
    ),
    of("egress.service", EGRESS, "Egress services"),
    of("files.path", FILES, "Files and folders"),
    of("files.pin", FILES, "Pinned snapshots"),
];

// The programs that keep owned items, each once, in the order `KINDS` names them.
pub static PROGRAMS: [&str; 6] = [CHAT, CONVERSATIONS, FORGE, HARNESS, EGRESS, FILES];

pub fn kind(name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.name == name)
}
