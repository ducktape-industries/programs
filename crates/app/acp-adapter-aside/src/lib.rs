//! Aside's adapter: how Aside is set up on a person's computer, and what it does its own way in the
//! Agent Client Protocol. It is asked by the `acp-adapter` trait (`crates/traits/acp-adapter`) alone.
mod adapter;
#[cfg(all(test, unix))]
mod command;
#[cfg(test)]
mod tests;

pub use acp_adapter_aside_contract::*;
pub use adapter::AcpAdapterAside;

pub fn describe(op: &Op) -> describe::Description {
    match *op {}
}
