//! How a person gives the pool an account of each provider: the ways each provider offers (a key it
//! issues, or a plan's browser sign-in) with every fact a sign-in needs, read by the model program
//! alone, and the product a person knows each provider by. Each provider's values live in its module.
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest as _, Sha256};

use crate::adapt::Provider;
use crate::{anthropic, codex, google};

pub const GRANT_HEADER: &str = "authorization";
pub const GRANT_PREFIX: &str = "Bearer ";

#[derive(Debug, PartialEq, Eq)]
pub struct Offering {
    pub provider: Provider,
    pub name: &'static str,
    pub product: &'static str,
    pub ways: &'static [Way],
    pub naming: Option<Naming>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Naming {
    pub prefix: &'static str,
    pub families: &'static [&'static str],
    pub family_last: bool,
    pub dated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Said {
    pub english: &'static str,
    pub korean: &'static str,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Way {
    pub id: &'static str,
    pub name: Said,
    pub base: &'static str,
    pub entry: Entry,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Entry {
    Key(Keyed),
    Plan(&'static Plan),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Keyed {
    pub header: &'static str,
    pub prefix: &'static str,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub authorize_url: &'static str,
    pub token_url: &'static str,
    pub client_id: &'static str,
    pub scopes: &'static [&'static str],
    pub redirect_uri: &'static str,
    pub form: bool,
    pub params: &'static [(&'static str, &'static str)],
    pub headers: &'static [(&'static str, &'static str)],
    pub claims: &'static [(&'static str, &'static str)],
}

pub const OFFERINGS: &[Offering] = &[
    Offering {
        provider: Provider::Anthropic,
        name: "Anthropic",
        product: "Claude",
        ways: anthropic::WAYS,
        naming: Some(anthropic::NAMING),
    },
    Offering {
        provider: Provider::Codex,
        name: "OpenAI",
        product: "ChatGPT",
        ways: codex::WAYS,
        naming: Some(codex::NAMING),
    },
    Offering {
        provider: Provider::Google,
        name: "Google",
        product: "Gemini",
        ways: google::WAYS,
        naming: None,
    },
];

pub fn offering(provider: &str) -> Option<&'static Offering> {
    OFFERINGS
        .iter()
        .find(|offering| offering.provider.word() == provider)
}

pub fn way(provider: &str, way: &str) -> Option<&'static Way> {
    offering(provider)?
        .ways
        .iter()
        .find(|offered| offered.id == way)
}

pub fn way_held(provider: &str, base: &str, is_plan: bool) -> Option<&'static Way> {
    let mut ways = offering(provider)?.ways.iter();
    ways.find(|way| way.base == base && way.is_plan() == is_plan)
}

impl Way {
    pub fn is_plan(&self) -> bool {
        matches!(self.entry, Entry::Plan(_))
    }
}

impl Offering {
    pub fn plan(&self) -> Option<&'static Way> {
        self.ways.iter().find(|way| way.is_plan())
    }
}

impl Keyed {
    pub fn header_value(&self, key: &str) -> (String, String) {
        (self.header.to_owned(), format!("{}{key}", self.prefix))
    }
}

impl Plan {
    pub fn comes_back_here(&self) -> bool {
        let Some(rest) = self.redirect_uri.strip_prefix("http://") else {
            return false;
        };
        let host = rest.split(['/', ':']).next().unwrap_or_default();
        matches!(host, "localhost" | "127.0.0.1")
    }

    pub fn authorize(&self, challenge: &str, state: &str) -> String {
        let mut pairs = vec![
            ("response_type", "code".to_owned()),
            ("client_id", self.client_id.to_owned()),
            ("redirect_uri", self.redirect_uri.to_owned()),
            ("code_challenge", challenge.to_owned()),
            ("code_challenge_method", "S256".to_owned()),
            ("state", state.to_owned()),
        ];
        if !self.scopes.is_empty() {
            pairs.push(("scope", self.scopes.join(" ")));
        }
        for (name, value) in self.params {
            pairs.push((name, (*value).to_owned()));
        }
        let query: Vec<String> = pairs
            .iter()
            .map(|(name, value)| format!("{}={}", encoded(name), encoded(value)))
            .collect();
        format!("{}?{}", self.authorize_url, query.join("&"))
    }
}

pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// What a node derives from its one secret for a sign-in, alike however often it is asked.
#[derive(Clone, Copy, Debug)]
pub enum Part {
    Verifier,
    Seat,
}

pub fn derived(secret: &[u8], sign_in: u64, part: Part) -> [u8; 32] {
    let part: &[u8] = match part {
        Part::Verifier => b"sign-in/verifier/",
        Part::Seat => b"sign-in/seat/",
    };
    let mut hashed = Sha256::new();
    hashed.update(part);
    hashed.update(sign_in.to_be_bytes());
    hashed.update(secret);
    hashed.finalize().into()
}

pub fn verifier(secret: &[u8], sign_in: u64) -> String {
    URL_SAFE_NO_PAD.encode(derived(secret, sign_in, Part::Verifier))
}

pub fn returned(pasted: &str) -> (String, Option<String>) {
    let pasted = pasted.trim();
    if let Some((_, query)) = pasted.split_once('?') {
        let query = query.split('#').next().unwrap_or_default();
        let pairs: Vec<(String, String)> = query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(name, value)| (decoded(name), decoded(value)))
            .collect();
        let named = |wanted: &str| {
            let found = pairs.iter().find(|(name, _)| name == wanted);
            found.map(|(_, value)| value.clone())
        };
        if let Some(code) = named("code") {
            return (code, named("state"));
        }
    }
    match pasted.split_once('#') {
        Some((code, state)) => (code.to_owned(), Some(state.to_owned())),
        None => (pasted.to_owned(), None),
    }
}

fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
        match unreserved {
            true => out.push(byte as char),
            false => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = bytes[at] == b'%' && at + 2 < bytes.len();
        let hex = escaped
            .then(|| std::str::from_utf8(&bytes[at + 1..at + 3]).ok())
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[at], hex) {
            (_, Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (b'+', None) => {
                out.push(b' ');
                at += 1;
            }
            (byte, None) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
