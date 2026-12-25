//! AWS Signature Version 4 over one S3 request whose path carries no query: what is signed is the
//! method, the path, the host, the time and the digest of the body. The time and the region are the
//! server's to say: one that refuses ours tells its own, and is asked again by them.
use std::cell::RefCell;

use abi::role::halo::http::Response;
use sha2::{Digest, Sha256};

use crate::server;
use crate::time::{stamp, told};

/// How far from its own clock S3 takes a request's time, in seconds.
const SKEW: u64 = 15 * 60;

/// How often one request is signed again: once for the server's clock, once for its region.
const CORRECTIONS: usize = 2;

/// A hash block of SHA-256, which HMAC pads its key to.
const BLOCK: usize = 64;

pub(crate) struct Key {
    pub id: String,
    pub secret: String,
}

/// What a request is signed for: the server's time and region, as far as it told them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Scope {
    pub at: u64,
    pub region: String,
}

impl Scope {
    /// The scope an answer tells, and whether it refused this one for another time or region.
    fn told(self, answer: &Response) -> (Scope, bool) {
        let refused = matches!(answer.status, 400 | 403);
        let region = match refused {
            true => server::region(answer).unwrap_or_else(|| self.region.clone()),
            false => self.region.clone(),
        };
        let at = told(&answer.headers).unwrap_or(self.at);
        let other = region != self.region || at.abs_diff(self.at) > SKEW;
        (Scope { at, region }, refused && other)
    }
}

/// What the server answers to a request `sent` for the scope given, which stays as it told it.
pub(crate) async fn answered<E>(
    scope: &RefCell<Scope>,
    sent: impl AsyncFn(Scope) -> Result<Response, E>,
) -> Result<Response, E> {
    let mut corrections = 0..CORRECTIONS;
    loop {
        let signed = scope.borrow().clone();
        let answer = sent(signed.clone()).await?;
        let (told, refused) = signed.told(&answer);
        scope.replace(told);
        let again = refused && corrections.next().is_some();
        if !again {
            return Ok(answer);
        }
    }
}

pub(crate) struct Asked<'a> {
    pub method: &'a str,
    pub host: &'a str,
    pub scope: &'a Scope,
    pub path: &'a str,
    pub digest: [u8; 32],
    /// The bytes of the object asked for, as `range` says them, or none for all.
    pub range: Option<&'a str>,
}

/// HMAC-SHA256 by a key no longer than a hash block once it is hashed.
fn hmac(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut pad = [0u8; BLOCK];
    match key.len() > BLOCK {
        true => pad[..32].copy_from_slice(&Sha256::digest(key)),
        false => pad[..key.len()].copy_from_slice(key),
    }
    let inner = Sha256::new()
        .chain_update(pad.map(|byte| byte ^ 0x36))
        .chain_update(message)
        .finalize();
    Sha256::new()
        .chain_update(pad.map(|byte| byte ^ 0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

/// The signature of a request whose signed `headers` are in name order.
fn signature(asked: &Asked<'_>, headers: &[(&str, &str)], secret: &str) -> (String, String) {
    let time = stamp(asked.scope.at);
    let day = &time[..8];
    let names: Vec<&str> = headers.iter().map(|(name, _)| *name).collect();
    let names = names.join(";");
    let lines = headers
        .iter()
        .map(|(name, value)| format!("{name}:{value}\n"));
    let lines: String = lines.collect();
    let (method, path, digest) = (asked.method, asked.path, abi::hex(&asked.digest));
    let request = format!("{method}\n{path}\n\n{lines}\n{names}\n{digest}");
    let scope = format!("{day}/{}/s3/aws4_request", asked.scope.region);
    let hashed = abi::hex(&Sha256::digest(request.as_bytes()));
    let signs = format!("AWS4-HMAC-SHA256\n{time}\n{scope}\n{hashed}");
    let first = format!("AWS4{secret}").into_bytes();
    let parts = scope.split('/');
    let key = parts.fold(first, |key, part| hmac(&key, part.as_bytes()).to_vec());
    (scope, abi::hex(&hmac(&key, signs.as_bytes())))
}

/// The headers a request carries beside its host, which the halo writes itself.
pub(crate) fn headers(asked: &Asked<'_>, key: &Key) -> Vec<(String, String)> {
    let (time, digest) = (stamp(asked.scope.at), abi::hex(&asked.digest));
    let mut signs = vec![("host", asked.host)];
    signs.extend(asked.range.map(|range| ("range", range)));
    signs.push(("x-amz-content-sha256", &digest));
    signs.push(("x-amz-date", &time));
    let (scope, signature) = signature(asked, &signs, &key.secret);
    let names: Vec<&str> = signs.iter().map(|(name, _)| *name).collect();
    let names = names.join(";");
    let by = &key.id;
    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={by}/{scope}, SignedHeaders={names}, Signature={signature}"
    );
    let mut carried = vec![("authorization".to_owned(), authorization)];
    let signed = signs.iter().filter(|(name, _)| *name != "host");
    carried.extend(signed.map(|(name, value)| ((*name).to_owned(), (*value).to_owned())));
    carried
}
