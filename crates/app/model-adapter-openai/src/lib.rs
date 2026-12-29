//! OpenAI's adapter: how a network's ChatGPT and OpenAI accounts are called, `Responses` under the Codex
//! surface a plan opens or the API a key opens, and what a person signs in to for one. It is asked by
//! the `model-adapter` trait (`crates/traits/model-adapter`) alone.
mod about;
mod program;
pub mod wire;

pub use model_adapter_openai_contract::*;
pub use program::ModelAdapterOpenai;

pub fn describe(op: &Op) -> describe::Description {
    match *op {}
}
