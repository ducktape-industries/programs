//! Grok Build's adapter: how Grok Build is set up on a person's computer, and what it does its own way in the
//! Agent Client Protocol. It is asked by the `acp-adapter` trait (`crates/traits/acp-adapter`) alone.
mod adapter;
mod install;
#[cfg(test)]
mod tests;

pub use acp_adapter_grok_build_contract::*;
pub use adapter::AcpAdapterGrokBuild;

pub fn describe(op: &Op) -> describe::Description {
    match *op {}
}
