//! What a view shows of who may change something, by the ownership role: "Who can edit" on one item with
//! its sheets (`item.rs`), a policy's facts (`facts.rs`), policies and parties in words, an owner's
//! policies read whole, and the steps that set who writes an item (`link.rs`).

#[macro_use(say)]
extern crate view as _;

pub mod facts;
pub mod item;
pub mod link;
mod reads;
mod screens;
mod words;

#[cfg(test)]
mod tests;

pub use item::{Held, Item, Label, Standing};
pub use reads::{Holdings, holdings, named};
pub use screens::Screens;
pub use words::{party, policy_name, writers};

view::sentences!();
