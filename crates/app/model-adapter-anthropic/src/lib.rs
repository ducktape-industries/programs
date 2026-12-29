//! Anthropic's adapter: how a network's Claude accounts are called, `Messages` under
//! `https://api.anthropic.com`, and what a person signs in to for one. It is asked by the
//! `model-adapter` trait (`crates/traits/model-adapter`) alone.
mod about;
mod program;
pub mod wire;

pub use model_adapter_anthropic_contract::*;
pub use program::ModelAdapterAnthropic;

pub fn describe(op: &Op) -> describe::Description {
    match *op {}
}
