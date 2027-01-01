//! One HTTP exchange on the door's stream, read and answered by `halo_http`: what was asked, and the
//! forms and links in it, read and written.
use abi::role::halo::HttpAsked;
use halo_http::percent_decoded;
pub(crate) use halo_http::{Answer, body, body_within, finish, write};
use serde_json::json;

/// What anybody may send or have fetched: what the address of `/authorize` can carry, 16 KiB at the proxies
/// that lead to a door, since a form repeats that address and a registration comes back in it.
pub(crate) const FORM_BYTES: usize = 16 << 10;

pub(crate) fn too_long() -> Answer {
    let why = format!("the body is longer than {FORM_BYTES} bytes");
    let body = json!({ "error": "invalid_request", "error_description": why });
    Answer::json(413, &body)
}

pub(crate) struct Asked {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) query: Vec<(String, String)>,
    pub(crate) headers: Vec<(String, Vec<u8>)>,
    pub(crate) body: Vec<u8>,
}

impl Asked {
    pub(crate) fn of(asked: &HttpAsked) -> Asked {
        let path = match asked.path.is_empty() {
            true => "/".to_owned(),
            false => asked.path.clone(),
        };
        Asked {
            method: asked.method.to_ascii_uppercase(),
            path,
            query: decoded(&asked.query),
            headers: asked.headers.clone(),
            body: Vec::new(),
        }
    }

    pub(crate) fn header(&self, name: &str) -> Option<String> {
        self.headers
            .iter()
            .find(|(named, _)| named.eq_ignore_ascii_case(name))
            .and_then(|(_, value)| String::from_utf8(value.clone()).ok())
    }

    pub(crate) fn origin(&self) -> String {
        let host = self
            .header("x-forwarded-host")
            .or_else(|| self.header("host"))
            .unwrap_or_default();
        let scheme = self
            .header("x-forwarded-proto")
            .unwrap_or_else(|| "http".to_owned());
        format!("{scheme}://{host}")
    }

    pub(crate) fn base(&self) -> String {
        connect::issuer(&self.origin())
    }

    pub(crate) fn languages(&self) -> Vec<String> {
        let header = self.header("accept-language").unwrap_or_default();
        let mut wanted: Vec<(f32, String)> = header
            .split(',')
            .filter_map(|one| {
                let (tag, weight) = one.split_once(";q=").unwrap_or((one, "1"));
                let weight = weight.trim().parse().ok()?;
                Some((weight, tag.trim().to_owned()))
            })
            .collect();
        wanted.sort_by(|(one, _), (other, _)| other.total_cmp(one));
        wanted.into_iter().map(|(_, tag)| tag).collect()
    }

    pub(crate) fn form(&self) -> Vec<(String, String)> {
        decoded(&String::from_utf8_lossy(&self.body))
    }
}

pub(crate) fn field<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(named, _)| named == name)
        .map(|(_, value)| value.as_str())
}

pub(crate) fn decoded(text: &str) -> Vec<(String, String)> {
    text.split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            (unescaped(name), unescaped(value))
        })
        .collect()
}

fn unescaped(text: &str) -> String {
    percent_decoded(&text.replace('+', " "))
}

pub(crate) fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

pub(crate) fn escaped(text: &str) -> String {
    text.chars()
        .map(|one| match one {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            '"' => "&quot;".to_owned(),
            '\'' => "&#39;".to_owned(),
            other => other.to_string(),
        })
        .collect()
}
