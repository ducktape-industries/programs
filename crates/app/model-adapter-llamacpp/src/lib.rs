//! llama.cpp's adapter: how a network's agents are answered by a model on a computer of their own, which
//! llama.cpp's server (`llama-server`) runs there. It is asked by the `model-adapter` trait
//! (`crates/traits/model-adapter`), and says by the `harness-provider` trait that model takes the turns
//! of agents whose settings name it.
mod about;
mod program;
mod server;

pub use model_adapter_llamacpp_contract::*;
pub use program::ModelAdapterLlamacpp;
pub use server::LlamaCpp;

pub fn describe(op: &Op) -> describe::Description {
    match *op {}
}
