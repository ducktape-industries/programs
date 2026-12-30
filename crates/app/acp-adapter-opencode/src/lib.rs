//! OpenCode's adapter: how OpenCode is set up on a person's computer, and what it does its own way in the
//! Agent Client Protocol. It is asked by the `acp-adapter` trait (`crates/traits/acp-adapter`) alone.
mod adapter;
#[cfg(test)]
mod tests;

pub use acp_adapter_opencode_contract::*;
pub use adapter::AcpAdapterOpencode;

pub fn describe(op: &Op) -> describe::Description {
    match *op {}
}
