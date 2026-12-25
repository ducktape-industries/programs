//! The server and bucket an address and a name lead to, and what the server's refusals mean.
use abi::role::halo::http::Response;

/// Where a bucket's objects are, each at `<origin>/<bucket>/<name>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Server {
    pub origin: String,
    pub host: String,
    pub bucket: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    NoObject(String),
    TooLarge(String),
    Other(String),
}

/// The region an answer names its bucket or itself to be in.
pub(crate) fn region(answer: &Response) -> Option<String> {
    let mut headers = answer.headers.iter();
    let named = headers.find(|(name, _)| name.eq_ignore_ascii_case("x-amz-bucket-region"));
    if let Some((_, region)) = named {
        return Some(region.clone());
    }
    let xml = String::from_utf8_lossy(&answer.body);
    let region = tagged(&xml, "Region")?.trim();
    (!region.is_empty()).then(|| region.to_owned())
}

fn encoded(path: &str) -> String {
    let plain = |byte: &u8| byte.is_ascii_alphanumeric() || b"-._~/".contains(byte);
    let bytes = path.bytes();
    bytes
        .map(|byte| match plain(&byte) {
            true => char::from(byte).to_string(),
            false => format!("%{byte:02X}"),
        })
        .collect()
}

/// The text of the first `<name>` in an answer's XML.
fn tagged<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let (_, after) = xml.split_once(&format!("<{name}>"))?;
    let (text, _) = after.split_once(&format!("</{name}>"))?;
    Some(text)
}

impl Server {
    /// The address may end in the bucket's name, as R2 shows it.
    pub(crate) fn named(address: &str, bucket: &str) -> Result<Server, String> {
        let (scheme, rest) = match address.split_once("://") {
            Some(split) => split,
            None => ("https", address),
        };
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let path = path.trim_matches('/');
        let reached = matches!(scheme, "https" | "http") && !host.is_empty();
        let extra = !path.is_empty() && path != bucket;
        if !reached || extra {
            return Err(format!(
                "{address} is no S3 address: it is https:// and a host, with nothing after it"
            ));
        }
        let host = host.to_ascii_lowercase();
        Ok(Server {
            origin: format!("{scheme}://{host}"),
            bucket: bucket.to_owned(),
            host,
        })
    }

    /// The region a request is signed for until the server names its own: the one an `s3.<region>.`
    /// host reads as, `auto` as R2 has it, and S3's first for any other host.
    pub(crate) fn region(&self) -> &str {
        let parts: Vec<&str> = self.host.split('.').collect();
        match parts[..] {
            ["s3", region, _, _, ..] => region,
            _ if self.host.ends_with(".r2.cloudflarestorage.com") => "auto",
            _ => "us-east-1",
        }
    }

    pub(crate) fn path(&self, name: &str) -> String {
        encoded(&format!("/{}/{name}", self.bucket))
    }

    /// What kept the server from doing as asked, in its own words, or none where it did.
    pub(crate) fn refused(&self, answer: &Response) -> Option<Refused> {
        if (200..300).contains(&answer.status) {
            return None;
        }
        let xml = String::from_utf8_lossy(&answer.body);
        let code = tagged(&xml, "Code").unwrap_or_default();
        let said = tagged(&xml, "Message").unwrap_or_default();
        let (host, status) = (&self.host, answer.status);
        let words = [code, said].join(" ");
        let why = format!("{host} answered {status} {}", words.trim());
        let why = why.trim_end().to_owned();
        Some(match (status, code) {
            (404, "NoSuchKey") => Refused::NoObject(why),
            (413, _) | (_, "EntityTooLarge") => Refused::TooLarge(why),
            (301 | 307, _) => match region(answer) {
                Some(region) => Refused::Other(format!(
                    "{why}: the bucket is in {region}, so its address is the one that names {region}"
                )),
                None => Refused::Other(why),
            },
            (403, "AccessDenied") => Refused::Other(format!(
                "{why}: the key must be allowed to list the bucket and to read, write and delete in it"
            )),
            _ => Refused::Other(why),
        })
    }
}
