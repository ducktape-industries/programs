//! The `programs` program: the roster of programs a network runs and the changes scheduled to
//! it, by the validators' vote or by the account that holds a name (`Query::Owner`), whose change
//! lands at least [`NOTICE`] blocks after it is made. What the kernel asks of it: the README.
#[macro_use(say)]
extern crate sentence as _;

mod announced;
mod asked;
mod confirming;
mod held;
mod kept;
mod keys;
mod laid;
mod program;
mod ran;
mod readers;
mod rules;
#[cfg(test)]
mod tests;
mod turns;

pub use program::Programs;
pub use programs_contract::*;

sentence::sentences!();
