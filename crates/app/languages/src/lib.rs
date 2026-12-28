//! The `languages` program: it keeps nothing on chain. It exists so the network's `languages` role can name code that
//! carries the languages the app is to colour beside its own (`program/src/lib.rs`).
mod program;
#[cfg(test)]
mod tests;

pub use languages_contract::*;
pub use program::Languages;

pub fn describe((): &Op) -> describe::Description {
    describe::Description {
        title: "Nothing: the languages program takes no op".to_owned(),
        fields: Vec::new(),
    }
}
