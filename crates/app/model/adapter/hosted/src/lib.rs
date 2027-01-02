//! One adapter for many AI companies: they are called alike, so what differs is a row (`services`) and the code
//! is one. It runs under a name for each of them, such as `model-adapter-openrouter`, and finds its row by the
//! name it is asked as (`Adapter::under`).
mod program;
mod says;
mod service;
mod services;

pub use model_adapter_hosted_contract::*;
pub use program::ModelAdapterHosted;

/// The word of each company this code calls, the last part of the name it runs under for that company.
pub fn words() -> impl Iterator<Item = &'static str> {
    services::SERVICES
        .iter()
        .map(|service| service.server.provider)
}

pub fn describe(op: &Op) -> describe::Description {
    match *op {}
}

sentence::sentences!();
