//! What harness and the screens over it know of the providers themselves, in the order a new team
//! starts on them. Each says the same of itself in its adapter (`model_adapter_trait::About`), which
//! this follows until harness asks `model` for it.
use model_wire::Offered;
use model_wire::naming::Naming;

pub struct Known {
    pub word: &'static str,
    pub name: &'static str,
    /// What people know its models by.
    pub product: &'static str,
    /// The model a picture is drawn with where the asker names none. None: it draws none.
    pub draws_with: Option<&'static str>,
    /// How long, in milliseconds, it holds a conversation it was sent.
    pub remembers: Option<u64>,
}

pub const KNOWN: [Known; 3] = [
    Known {
        word: "anthropic",
        name: "Anthropic",
        product: "Claude",
        draws_with: None,
        remembers: Some(60 * 60 * 1000),
    },
    Known {
        word: "openai",
        name: "OpenAI",
        product: "ChatGPT",
        draws_with: Some("gpt-image-2.5-flare"),
        remembers: Some(30 * 60 * 1000),
    },
    Known {
        word: "google",
        name: "Google",
        product: "Gemini",
        draws_with: Some("gemini-nano-banana-3"),
        remembers: None,
    },
];

/// Whether a provider is written as a program is, `<owner>/<name>`: the program of that name answers
/// it then, where it runs, and not an account of the network's pool.
pub fn names_a_program(provider: &str) -> bool {
    provider.contains('/')
}

pub fn known(provider: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|known| known.word == provider)
}

pub fn starts_on<'a>(ready: &[&'a str]) -> Option<&'a str> {
    let is_ready = |word: &str| ready.iter().copied().find(|provider| *provider == word);
    let known = KNOWN.iter().find_map(|known| is_ready(known.word));
    known.or_else(|| ready.first().copied())
}

pub fn namings() -> Vec<(String, Naming)> {
    let naming = |prefix: &str, families: &[&str], family_last: bool| Naming {
        prefix: prefix.to_owned(),
        families: families.iter().map(|family| (*family).to_owned()).collect(),
        family_last,
        dated: !family_last,
    };
    let claude = naming("claude", &["Opus", "Fable", "Haiku"], false);
    let gpt = naming("gpt", &["Astra", "Sol", "Terra", "Luna"], true);
    vec![("anthropic".to_owned(), claude), ("openai".to_owned(), gpt)]
}

/// The model a turn that draws goes to, of those the provider offers.
pub fn draws(provider: &str, offered: &[Offered], asked: Option<&str>) -> Result<String, String> {
    let id = |offered: &Offered| offered.id.clone();
    if provider == "openai" {
        let ranked = offered.iter().find(|offered| offered.priority.is_some());
        return ranked
            .map(id)
            .ok_or_else(|| format!("{provider} ranks none of its models to draw with"));
    }
    let asked = asked.map(str::trim).filter(|model| !model.is_empty());
    if let Some(model) = asked {
        return Ok(model.to_owned());
    }
    let usual = known(provider).and_then(|known| known.draws_with);
    let usual = offered
        .iter()
        .find(|offered| Some(offered.id.as_str()) == usual);
    let any = || offered.iter().find(|offered| offered.draws);
    usual
        .or_else(any)
        .map(id)
        .ok_or_else(|| format!("{provider} offers no image generation model"))
}
