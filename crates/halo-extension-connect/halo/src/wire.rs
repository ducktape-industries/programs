//! One HTTP exchange on the door's stream: the request's body read to its end, forms and links
//! read and written, and the answer framed as halo's door reads it (a u32 little-endian length, the
//! borsh HttpAnswer, then the body).
use abi::role::halo::{HttpAnswer, HttpAsked, LANE as LANE_TARGET, LaneAsk, StreamId};
use program::{Ctx, Error};
use serde_json::Value;

pub(crate) struct Asked {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) query: Vec<(String, String)>,
    pub(crate) headers: Vec<(String, Vec<u8>)>,
    pub(crate) body: Vec<u8>,
}

impl Asked {
    pub(crate) fn of(asked: &HttpAsked, body: Vec<u8>) -> Asked {
        let path = match asked.path.is_empty() {
            true => "/".to_owned(),
            false => asked.path.clone(),
        };
        Asked {
            method: asked.method.to_ascii_uppercase(),
            path,
            query: decoded(&asked.query),
            headers: asked.headers.clone(),
            body,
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
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .filter(|hex| hex.iter().all(u8::is_ascii_hexdigit))
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                at += 1;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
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

pub(crate) struct Answer {
    pub(crate) status: u16,
    pub(crate) headers: Vec<(String, Vec<u8>)>,
    pub(crate) body: Vec<u8>,
}

impl Answer {
    pub(crate) fn empty(status: u16) -> Answer {
        Answer {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    fn typed(status: u16, content_type: &str, body: Vec<u8>) -> Answer {
        Answer {
            body,
            ..Answer::empty(status)
        }
        .with("content-type", content_type)
    }

    pub(crate) fn json(status: u16, value: &Value) -> Answer {
        Answer::typed(status, "application/json", value.to_string().into_bytes())
    }

    pub(crate) fn html(status: u16, page: String) -> Answer {
        Answer::typed(status, "text/html; charset=utf-8", page.into_bytes())
    }

    pub(crate) fn redirect(location: &str) -> Answer {
        Answer::empty(302).with("location", location)
    }

    pub(crate) fn with(mut self, name: &str, value: &str) -> Answer {
        self.headers
            .push((name.to_owned(), value.as_bytes().to_vec()));
        self
    }
}

pub(crate) fn framed(answer: Answer) -> Vec<u8> {
    let head = abi::encode(&HttpAnswer {
        status: answer.status,
        headers: answer.headers,
    });
    let mut bytes = (head.len() as u32).to_le_bytes().to_vec();
    bytes.extend(head);
    bytes.extend(answer.body);
    bytes
}

async fn lane(ctx: &Ctx, ask: &LaneAsk) -> Result<Vec<u8>, Error> {
    ctx.call_raw(LANE_TARGET, abi::encode(ask)).await
}

pub(crate) async fn body(ctx: &Ctx, stream: StreamId) -> Result<Vec<u8>, Error> {
    let mut body = Vec::new();
    loop {
        let bytes = lane(ctx, &LaneAsk::Read { stream }).await?;
        if bytes.is_empty() {
            return Ok(body);
        }
        body.extend(bytes);
    }
}

pub(crate) async fn answer(ctx: &Ctx, stream: StreamId, answer: Answer) -> Result<(), Error> {
    let bytes = framed(answer);
    lane(ctx, &LaneAsk::Write { stream, bytes }).await?;
    lane(ctx, &LaneAsk::Finish { stream }).await.map(drop)
}
