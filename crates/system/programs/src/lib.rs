//! The `programs` program: the roster of programs a network runs and the changes scheduled to
//! it, by the validators' vote or by the account that holds a name (`Query::Owner`), whose change
//! lands at least [`NOTICE`] blocks after it is made. What the kernel asks of it: the README.
mod program;
mod readers;
mod rules;
#[cfg(test)]
mod tests;

pub use program::Programs;
pub use programs_contract::*;
