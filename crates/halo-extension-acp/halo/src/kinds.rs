//! What is said of a step whose agent hides what its steps hold: its kind, by the protocol's own list, and
//! our words for that. An agent may write anything where a kind stands, so what is not on the list is said
//! as `other`.

/// A kind, and what a step of it does.
type Kind = (&'static str, &'static str);

const OTHER: Kind = ("other", "Take another kind of step");
const KINDS: [Kind; 9] = [
    ("read", "Read something"),
    ("edit", "Change something"),
    ("delete", "Delete something"),
    ("move", "Move something"),
    ("search", "Search for something"),
    ("execute", "Run a command"),
    ("think", "Think something through"),
    ("fetch", "Open something on the web"),
    ("switch_mode", "Change how it works"),
];

pub(crate) fn of(said: &str) -> Kind {
    let known = KINDS.into_iter().find(|(kind, _)| *kind == said);
    known.unwrap_or(OTHER)
}
