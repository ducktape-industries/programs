//! Google's adapter: how a network's Gemini accounts are called, `generateContent` under
//! `https://generativelanguage.googleapis.com/v1beta`, and where a person has a key of one. It is asked
//! by the `model-adapter` trait (`crates/traits/model-adapter`), and says by the `harness-provider`
//! trait that model takes the turns of agents whose settings name it.
mod about;
mod program;
pub mod wire;

pub use model_adapter_google_contract::*;
pub use program::ModelAdapterGoogle;

pub fn describe(op: &Op) -> describe::Description {
    match *op {}
}
