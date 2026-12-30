//! What a view shows of the ownership program's policies, once for every view that links it: the
//! kinds a default names, policies and parties in words, one owner's side read whole, "Who can
//! edit" on one item with its sheets (`item.rs`), and one policy's page (`page.rs`).

#[macro_use(say)]
extern crate view as _;

mod called;
pub mod item;
mod kinds;
pub mod link;
pub mod page;
mod reads;
mod words;

#[cfg(test)]
mod tests;

pub use item::{Held, Item, Label, Standing};
pub use kinds::{KINDS, Kind, PROGRAMS, kind};
pub use page::PolicyPage;
pub use reads::{Holdings, Items, holdings, items, with_scopes};
pub use words::{party, policy_name, scope, writers};

view::sentences!();
