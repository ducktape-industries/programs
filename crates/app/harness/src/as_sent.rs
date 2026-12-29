//! What a provider is sent of a request harness makes, as `model` has it put: fitted to who reads it, then
//! written by that provider's adapter.
use model_adapter_anthropic::{ModelAdapterAnthropic as Anthropic, wire as anthropic};
use model_adapter_google::ModelAdapterGoogle as Google;
use model_adapter_openai::{ModelAdapterOpenai as OpenAi, wire as openai};
use model_adapter_trait::fit::{self, Plains, Reader};
use model_adapter_trait::{About, Adapter, Plain, read_json};
use model_wire::{Block, Event, Offered, Request};
use serde_json::Value;

pub(crate) struct Seated {
    pub(crate) about: About,
    plain: fn(&Block) -> Plain,
    pub(crate) draws: fn(Vec<Offered>, Option<String>) -> Result<String, String>,
}

fn seated<T: Adapter>() -> Seated {
    Seated {
        about: T::about(),
        plain: T::plain,
        draws: T::draws,
    }
}

pub(crate) fn adapters() -> [Seated; 3] {
    [
        seated::<Anthropic>(),
        seated::<OpenAi>(),
        seated::<Google>(),
    ]
}

pub(crate) fn fitted(request: &Request, provider: &str) -> Request {
    let adapters = adapters();
    let of = |provider: &str| {
        let mut adapters = adapters.iter();
        adapters.find(|adapter| adapter.about.provider == provider)
    };
    let mut plains = Plains::new();
    for (writer, blocks) in fit::unread(request) {
        let writer = of(&writer).expect("an adapter for whoever wrote a block");
        plains.extend(blocks.into_iter().map(|(place, block)| {
            let block = read_json("Block", &block).expect("a block of the harness wire");
            (place, (writer.plain)(&block))
        }));
    }
    let reader = Reader {
        provider,
        seals: of(provider)
            .expect("an adapter for whoever is asked")
            .about
            .seals,
    };
    fit::fit(request, reader, &plains)
}

pub(crate) fn to_anthropic(request: &Request, ask: anthropic::Ask) -> Value {
    let request = anthropic::told_of_tools(fitted(request, anthropic::PROVIDER));
    anthropic::body(&request, ask)
}

pub(crate) fn to_openai(request: &Request) -> Value {
    openai::body(&fitted(request, openai::PROVIDER))
}

/// What a provider's events say on the harness wire, once no more of them come.
pub(crate) fn told<'a, F>(model: &str, events: impl IntoIterator<Item = &'a str>) -> Vec<Event>
where
    F: model_adapter_trait::events::Fold<Said = Event>,
{
    let mut fold = F::begun(model);
    let mut said: Vec<Event> = events
        .into_iter()
        .flat_map(|event| fold.event(event))
        .collect();
    if !matches!(said.last(), Some(Event::Reply(_) | Event::Failed(_))) {
        said.push(fold.cut());
    }
    said
}
