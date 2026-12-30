//! What a program that fills the role may leave out, each whole, with what nobody can do where it does.
//! The rest is what no program goes without: whose a key is, saying so, and who is in a group.
use program::Feature;

pub(crate) const OPTIONAL: &[Feature] = &[
    Feature {
        name: "sharing",
        without: "whoever owns something is the only one who can change it, and can let nobody else",
        asked: &["op LetWrite", "query Policies"],
    },
    Feature {
        name: "handing-over",
        without: "nothing can be handed to another owner",
        asked: &["op Transfer"],
    },
];
