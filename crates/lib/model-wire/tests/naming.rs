use model_wire::naming::{Model, newest, shown, starts_on};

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
    let rows = shown(&models);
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
    let rows = shown(&[model("google", "gemini-3-flash", " ")]);
    assert_eq!(rows[0].label, "gemini-3-flash");
}

#[test]
fn a_team_starts_on_the_first_offered_provider_that_is_ready_and_on_its_newest_model() {
    assert_eq!(starts_on(&["google", "openai"]), Some("openai"));
    assert_eq!(starts_on(&["openai", "anthropic"]), Some("anthropic"));
    assert_eq!(starts_on(&["unlisted"]), Some("unlisted"));
    assert_eq!(starts_on(&[]), None);
    let models = [
        model("anthropic", "claude-opus-4-1", "Claude Opus 4.1"),
        model("anthropic", "claude-opus-4-5", "Claude Opus 4.5"),
    ];
    assert_eq!(newest(&models), Some(models[1]));
    assert_eq!(newest(&[]), None);
}
