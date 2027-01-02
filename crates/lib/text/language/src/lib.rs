//! What a line of a language says, read by the build that takes a crate's pack, by whoever says it and by the program
//! that keeps a network's own lines: the pattern a line is written in (ICU MessageFormat: `{name}`,
//! `{count, plural, one {# reply} other {# replies}}`, and `{name, particle, 이/가}` for Korean) and what a language does
//! to a number.
#[cfg(any(feature = "known", test))]
pub mod known;
mod particle;
mod pattern;
mod rules;

pub use pattern::{Given, Pattern, Takes, Value, fits};
pub use rules::{Rules, Written};
