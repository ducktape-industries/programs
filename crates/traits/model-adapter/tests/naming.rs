//! How a provider's models are shown, by what two real adapters say of their names.
use model_adapter_anthropic::ModelAdapterAnthropic as Anthropic;
use model_adapter_openai::ModelAdapterOpenai as OpenAi;
use model_adapter_trait::naming::{Model, newest, shown};
use model_adapter_trait::{Adapter, Naming};

fn namings() -> Vec<(String, Naming)> {
    let abouts = [Anthropic::about(), OpenAi::about()];
    let named = abouts.map(|about| Some((about.provider, about.naming?)));
    named.into_iter().flatten().collect()
}

fn model<'a>(provider: &'a str, id: &'a str, name: &'a str) -> Model<'a> {
    Model { provider, id, name }
}

#[test]
fn each_family_shows_its_latest_release_first_and_the_rest_after() {
    let models = [
        model("anthropic", "claude-opus-4-20250514", "Claude Opus 4"),
        model("anthropic", "claude-opus-4-1", "Claude Opus 4.1"),
        model("anthropic", "claude-haiku-3-5", ""),
        model("openai", "gpt-5-sol", "GPT-5 Sol"),
        model("openai", "gpt-5-1-sol", ""),
        model("anthropic", "claude-instant", "Claude Instant"),
        model("google", "gemini-3-pro", "Gemini 3 Pro"),
    ];
    let namings = namings();
    let rows = shown(&models, &namings);
    let labels: Vec<(&str, bool)> = rows
        .iter()
        .map(|row| (row.label.as_str(), row.latest))
        .collect();
    assert_eq!(
        labels,
        [
            ("Opus 4.1", true),
            ("Haiku 3.5", true),
            ("Sol 5.1", true),
            ("Opus 4", false),
            ("Sol 5", false),
            ("Claude Instant", false),
            ("Gemini 3 Pro", false),
        ]
    );
    assert_eq!(rows[0].model.id, "claude-opus-4-1");
}

#[test]
fn a_model_with_no_name_is_shown_by_its_id() {
    let models = [model("google", "gemini-3-flash", " ")];
    assert_eq!(shown(&models, &namings())[0].label, "gemini-3-flash");
}

#[test]
fn the_newest_is_the_latest_of_the_first_family() {
    let models = [
        model("anthropic", "claude-opus-4-1", "Claude Opus 4.1"),
        model("anthropic", "claude-opus-4-5", "Claude Opus 4.5"),
    ];
    assert_eq!(newest(&models, &namings()), Some(models[1]));
    assert_eq!(newest(&[], &namings()), None);
}
