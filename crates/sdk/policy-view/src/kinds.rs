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

const CONVERSATIONS: &str = "ducktape-industries/conversations";

pub static KINDS: [Kind; 11] = [
    of("chat.channel", "chat", "Chat channels"),
    of("chat.message", CONVERSATIONS, "Chat messages"),
    of("forge.repo", "forge", "Forge repositories"),
    of("forge.settings", "forge", "Forge repository settings"),
    of("forge.change", "forge", "Forge changes"),
    of("forge.review", "forge", "Forge reviews"),
    of("harness.route", "harness", "Harness provider routes"),
    of(
        "harness.agent-conversation",
        "harness",
        "Agents' conversations",
    ),
    of("egress.service", "egress", "Egress services"),
    of("files.path", "files", "Files and folders"),
    of("files.pin", "files", "Pinned snapshots"),
];

// The programs that keep owned items, each once, in the order `KINDS` names them.
pub static PROGRAMS: [&str; 6] = ["chat", CONVERSATIONS, "forge", "harness", "egress", "files"];

pub fn kind(name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.name == name)
}
