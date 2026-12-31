//! Which addresses of the web are one thing, and what an address itself says of it. What people paste of
//! one file differs by who copied it and where in it they stood. So of a service known here a pattern says
//! which part names the thing, and of any other address only what says how somebody came by it is left out.
use std::collections::BTreeMap;

use super::host::host_in_ascii;
use crate::services::is_a_key;
use crate::{hashed, text};

const WEB: &str = "https://";

/// The longest path of a thing, in bytes, and the longest host it has room for beside a hash: an app
/// opens a view at 256 bytes at the most.
const PATH_AT_MOST: usize = 200;
const HOST_AT_MOST: usize = 180;

/// How the things of a service are known. A name in braces is one step of an address, one with two dots
/// one or several, one with a question mark none or one. Whatever stands after the pattern, or in a query
/// the pattern does not name, is a spot in the thing.
struct Service {
    at: &'static str,
    /// The one address all of them come to.
    is: &'static str,
    site: &'static str,
    /// What the address calls the thing.
    called: &'static str,
    /// Whether feeds reads how it stands at the service.
    is_read: bool,
}

const fn shown(
    at: &'static str,
    is: &'static str,
    site: &'static str,
    called: &'static str,
) -> Service {
    Service {
        at,
        is,
        site,
        called,
        is_read: false,
    }
}

const fn read(
    at: &'static str,
    is: &'static str,
    site: &'static str,
    called: &'static str,
) -> Service {
    Service {
        at,
        is,
        site,
        called,
        is_read: true,
    }
}

const SERVICES: &[Service] = &[
    shown(
        "figma.com/design/{key}/{name?}",
        "https://figma.com/design/{key}",
        "Figma",
        "{name}",
    ),
    shown(
        "figma.com/file/{key}/{name?}",
        "https://figma.com/design/{key}",
        "Figma",
        "{name}",
    ),
    shown(
        "figma.com/proto/{key}/{name?}",
        "https://figma.com/design/{key}",
        "Figma",
        "{name}",
    ),
    shown(
        "figma.com/board/{key}/{name?}",
        "https://figma.com/board/{key}",
        "FigJam",
        "{name}",
    ),
    shown(
        "figma.com/slides/{key}/{name?}",
        "https://figma.com/slides/{key}",
        "Figma Slides",
        "{name}",
    ),
    shown(
        "docs.google.com/{kind}/d/e/{id}/{view}",
        "https://docs.google.com/{kind}/d/e/{id}/{view}",
        "Google Docs",
        "",
    ),
    shown(
        "docs.google.com/{kind}/d/{id}",
        "https://docs.google.com/{kind}/d/{id}",
        "Google Docs",
        "",
    ),
    shown(
        "docs.google.com/{kind}/u/{number}/d/{id}",
        "https://docs.google.com/{kind}/d/{id}",
        "Google Docs",
        "",
    ),
    shown(
        "drive.google.com/file/d/{id}",
        "https://drive.google.com/file/d/{id}",
        "Google Drive",
        "",
    ),
    shown(
        "drive.google.com/file/u/{number}/d/{id}",
        "https://drive.google.com/file/d/{id}",
        "Google Drive",
        "",
    ),
    shown(
        "drive.google.com/drive/folders/{id}",
        "https://drive.google.com/drive/folders/{id}",
        "Google Drive",
        "",
    ),
    shown(
        "drive.google.com/drive/u/{number}/folders/{id}",
        "https://drive.google.com/drive/folders/{id}",
        "Google Drive",
        "",
    ),
    shown(
        "linear.app/{team}/issue/{id}/{name?}",
        "https://linear.app/{team}/issue/{id}",
        "Linear",
        "{id} {name}",
    ),
    shown(
        "{org}.atlassian.net/browse/{id}",
        "https://{org}.atlassian.net/browse/{id}",
        "Jira",
        "{id}",
    ),
    shown(
        "miro.com/app/board/{id}",
        "https://miro.com/app/board/{id}",
        "Miro",
        "",
    ),
    shown(
        "youtube.com/watch?v={id}",
        "https://youtube.com/watch?v={id}",
        "YouTube",
        "",
    ),
    shown(
        "m.youtube.com/watch?v={id}",
        "https://youtube.com/watch?v={id}",
        "YouTube",
        "",
    ),
    shown(
        "youtu.be/{id}",
        "https://youtube.com/watch?v={id}",
        "YouTube",
        "",
    ),
    shown(
        "youtube.com/live/{id}",
        "https://youtube.com/watch?v={id}",
        "YouTube",
        "",
    ),
    shown(
        "youtube.com/shorts/{id}",
        "https://youtube.com/watch?v={id}",
        "YouTube",
        "",
    ),
    shown(
        "trello.com/b/{id}/{name?}",
        "https://trello.com/b/{id}",
        "Trello",
        "{name}",
    ),
    read(
        "trello.com/c/{id}/{name?}",
        "https://trello.com/c/{id}",
        "Trello",
        "{name}",
    ),
    read(
        "github.com/{Owner}/{Repo}/issues/{number}",
        "https://github.com/{Owner}/{Repo}/issues/{number}",
        "GitHub",
        "{Owner}/{Repo} {number}",
    ),
    read(
        "github.com/{Owner}/{Repo}/pull/{number}",
        "https://github.com/{Owner}/{Repo}/issues/{number}",
        "GitHub",
        "{Owner}/{Repo} {number}",
    ),
    read(
        "codeberg.org/{Owner}/{Repo}/issues/{number}",
        "https://codeberg.org/{Owner}/{Repo}/issues/{number}",
        "Codeberg",
        "{Owner}/{Repo} {number}",
    ),
    read(
        "codeberg.org/{Owner}/{Repo}/pulls/{number}",
        "https://codeberg.org/{Owner}/{Repo}/issues/{number}",
        "Codeberg",
        "{Owner}/{Repo} {number}",
    ),
    read(
        "gitlab.com/{project..}/-/issues/{number}",
        "https://gitlab.com/{project}/-/issues/{number}",
        "GitLab",
        "{project} {number}",
    ),
    read(
        "gitlab.com/{project..}/-/merge_requests/{number}",
        "https://gitlab.com/{project}/-/merge_requests/{number}",
        "GitLab",
        "{project} {number}",
    ),
    shown(
        "{site}/{project..}/-/issues/{number}",
        "https://{site}/{project}/-/issues/{number}",
        "",
        "{project} {number}",
    ),
    shown(
        "{site}/{project..}/-/merge_requests/{number}",
        "https://{site}/{project}/-/merge_requests/{number}",
        "",
        "{project} {number}",
    ),
];

/// What a query says of how somebody came by an address, and nothing of what it opens.
const CAME_BY: [&str; 8] = [
    "fbclid", "gclid", "igshid", "mc_cid", "mc_eid", "msclkid", "ref_src", "yclid",
];

/// A thing as its address has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Known {
    /// The rest of its link, a slash between its steps.
    pub path: String,
    /// Whether the address can't be had back from that.
    pub is_a_hash: bool,
    /// The address as it was given, at the very spot in the thing.
    pub opens: String,
    /// The service it is at, or its host.
    pub site: String,
    /// What the address calls it, where it does.
    pub called: Option<String>,
    /// The one address it is read by, where feeds reads how it stands at its service.
    pub read_at: Option<String>,
}

/// Why an address is no thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Not {
    OfTheWeb,
    Open,
}

impl std::fmt::Display for Not {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(match self {
            Not::OfTheWeb => "an address outside this network begins with https://, and names a site",
            Not::Open => {
                "whoever has this address reads by it what is not open to all, and everybody here reads what is linked: take the key out of it, or the address of the page it leads to"
            }
        })
    }
}

/// The thing an address opens. What the service's own row says comes first, and its length is measured last.
pub(crate) fn known(address: &str, hash: impl FnOnce(&str) -> [u8; 32]) -> Result<Known, Not> {
    let address = address.trim();
    let place = address.strip_prefix(WEB).ok_or(Not::OfTheWeb)?;
    let given = Given::read(place).ok_or(Not::OfTheWeb)?;
    if is_a_key(address) {
        return Err(Not::Open);
    }
    let of_a_service = SERVICES.iter().find_map(|service| service.known(&given));
    let of_a_service = of_a_service.or_else(|| of_notion(&given));
    let (is, site, called, is_read) = match of_a_service {
        Some(known) => known,
        None => (given.whole(), given.host.clone(), None, false),
    };
    let form = path_of(&is);
    let opens_in_every_app = form.len() <= PATH_AT_MOST && !form.split('/').any(is_a_way);
    let path = match opens_in_every_app {
        true => form,
        false => hashed(&given.host, &hex(&hash(&form))),
    };
    Ok(Known {
        path,
        is_a_hash: !opens_in_every_app,
        opens: address.to_owned(),
        site,
        called: called.map(|called| text::cut(&text::line(&called), CALLED_LETTERS)),
        read_at: is_read.then_some(is),
    })
}

const CALLED_LETTERS: usize = 300;

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn path_of(address: &str) -> String {
    let steps = address.split('/').filter(|step| !step.is_empty());
    steps.collect::<Vec<_>>().join("/")
}

/// What stands in a query or after `#` as a path has it back: no slash beside another, and none at its end.
fn as_a_path_has_it(part: &str) -> String {
    let steps = path_of(part);
    match part.starts_with('/') && !steps.is_empty() {
        true => format!("/{steps}"),
        false => steps,
    }
}

/// Whether a step only says where to go from the one before it.
fn is_a_way(step: &str) -> bool {
    step == "." || step == ".."
}

type OfAService = (String, String, Option<String>, bool);

/// An address as it was pasted, taken apart.
struct Given {
    /// Written small and in ASCII, without what goes without saying: `www.` and the port.
    host: String,
    steps: Vec<String>,
    asks: Vec<String>,
    /// What stands after `#`, where a site has its pages there and not only a spot in one.
    page: Option<String>,
}

/// A host without the `www.` that goes without saying, which it does before the name of a site.
fn without_www(host: &str) -> &str {
    let mut host = host;
    while let Some(site) = host.strip_prefix("www.").filter(|site| site.contains('.')) {
        host = site;
    }
    host
}

impl Given {
    fn read(place: &str) -> Option<Given> {
        let (place, spot) = place.split_once('#').unwrap_or((place, ""));
        let (place, query) = place.split_once('?').unwrap_or((place, ""));
        let (host, path) = place.split_once('/').unwrap_or((place, ""));
        let host = without_www(&host_in_ascii(host.trim_end_matches(":443"))).to_owned();
        let is_of_a_host = |byte: u8| byte.is_ascii_alphanumeric() || b"-._:[]@".contains(&byte);
        let is_a_host =
            !host.is_empty() && host.len() <= HOST_AT_MOST && host.bytes().all(is_of_a_host);
        let mut steps = Vec::new();
        for step in path.split('/').map(spelled) {
            match step.as_str() {
                "" | "." => {}
                ".." => drop(steps.pop()),
                _ => steps.push(step),
            }
        }
        let spelled_there = |part: &str| spelled(&as_a_path_has_it(part));
        let asks = query.split('&').map(spelled_there);
        let page = spelled_there(spot);
        let is_a_page = page.starts_with(['/', '!']) && page != "!";
        is_a_host.then(|| Given {
            host,
            steps,
            asks: asks.filter(|ask| !ask.is_empty()).collect(),
            page: is_a_page.then_some(page),
        })
    }

    fn asked(&self, name: &str) -> Option<&str> {
        let said = |ask: &'_ String| ask.split_once('=').is_some_and(|(of, _)| of == name);
        let ask = self.asks.iter().find(|ask| said(ask))?;
        ask.split_once('=').map(|(_, said)| said)
    }

    /// The address with nothing in it that says how somebody came by it, or where in the page they stood.
    fn whole(&self) -> String {
        let opens = |ask: &&String| {
            let name = ask.split('=').next().unwrap_or_default();
            !name.starts_with("utm_") && !CAME_BY.contains(&name)
        };
        let asks: Vec<&str> = { self.asks.iter() }
            .filter(opens)
            .map(String::as_str)
            .collect();
        let mut whole = format!("{WEB}{}/{}", self.host, self.steps.join("/"));
        if !asks.is_empty() {
            whole.push('?');
            whole.push_str(&asks.join("&"));
        }
        if let Some(page) = &self.page {
            whole.push('#');
            whole.push_str(page);
        }
        whole
    }
}

/// Whether a letter beyond ASCII stands for itself in an address. White space is none: at the end of one it
/// would be lost.
fn is_of_a_script(letter: char) -> bool {
    !letter.is_ascii() && !letter.is_control() && !letter.is_whitespace()
}

/// A part of an address in the one way it is written: a letter of any script stands for itself, and what is
/// none as its bytes, in capitals, where it was written so or can't stand in an address.
fn spelled(part: &str) -> String {
    let mut spelled = String::with_capacity(part.len());
    let mut left = part;
    while let Some(letter) = left.chars().next() {
        let run = escaped_run(left);
        if run.is_empty() {
            let stands = is_of_a_script(letter) || letter.is_ascii_graphic() && letter != '%';
            match stands {
                true => spelled.push(letter),
                false => spelled.push_str(&as_bytes(letter.encode_utf8(&mut [0; 4]).as_bytes())),
            }
            left = &left[letter.len_utf8()..];
            continue;
        }
        left = &left[run.len() * 3..];
        for chunk in run.utf8_chunks() {
            for letter in chunk.valid().chars() {
                let is_a_letter = letter.is_ascii_alphanumeric() || "-._~".contains(letter);
                let stands = is_a_letter || is_of_a_script(letter);
                match stands {
                    true => spelled.push(letter),
                    false => {
                        spelled.push_str(&as_bytes(letter.encode_utf8(&mut [0; 4]).as_bytes()));
                    }
                }
            }
            spelled.push_str(&as_bytes(chunk.invalid()));
        }
    }
    spelled
}

fn as_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("%{byte:02X}")).collect()
}

/// The bytes a text begins with that are written as `%XX`.
fn escaped_run(text: &str) -> Vec<u8> {
    let mut left = text.as_bytes();
    let mut run = Vec::new();
    while let Some((b'%', rest)) = left.split_first() {
        let Some(byte) = escaped(rest.get(..2)) else {
            break;
        };
        run.push(byte);
        left = rest.get(2..).unwrap_or_default();
    }
    run
}

fn escaped(digits: Option<&[u8]>) -> Option<u8> {
    let digits = std::str::from_utf8(digits?).ok()?;
    let is_hex = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    is_hex
        .then(|| u8::from_str_radix(digits, 16).ok())
        .flatten()
}

/// What each name of a pattern stands for.
type Named = BTreeMap<&'static str, String>;

impl Service {
    fn known(&self, given: &Given) -> Option<OfAService> {
        let named = self.named(given)?;
        let site = match self.site {
            "" => given.host.as_str(),
            site => site,
        };
        let named_in_words = |(name, said): (&&'static str, &String)| match *name {
            "name" => ("name", words(said).unwrap_or_default()),
            name => (name, said.clone()),
        };
        let called = filled(self.called, &named.iter().map(named_in_words).collect());
        let called = Some(called.trim().to_owned()).filter(|called| !called.is_empty());
        Some((
            filled(self.is, &named),
            site.to_owned(),
            called,
            self.is_read,
        ))
    }

    fn named(&self, given: &Given) -> Option<Named> {
        let mut named = Named::new();
        let (place, query) = self
            .at
            .split_once('?')
            .filter(|(_, ask)| ask.contains('='))
            .unwrap_or((self.at, ""));
        let (host, steps) = place.split_once('/')?;
        is_host(host, given, &mut named)?;
        let mut left = given.steps.as_slice();
        let mut steps = steps.split('/');
        while let Some(step) = steps.next() {
            let Some(name) = in_braces(step) else {
                let (first, rest) = left.split_first()?;
                left = (first == step).then_some(rest)?;
                continue;
            };
            if let Some(name) = name.strip_suffix("..") {
                let until = steps.next()?;
                let ends = left.iter().position(|step| step == until)?;
                let several = left.get(..ends).filter(|several| !several.is_empty())?;
                named.insert(name, several.join("/"));
                left = left.get(ends + 1..)?;
                continue;
            }
            let is_there = left.split_first();
            if let (Some(name), None) = (name.strip_suffix('?'), is_there) {
                named.insert(name, String::new());
                continue;
            }
            let (first, rest) = is_there?;
            named.insert(name.trim_end_matches('?'), one(name, first)?);
            left = rest;
        }
        if let Some((asked, name)) = query.split_once('=') {
            named.insert(in_braces(name)?, given.asked(asked)?.to_owned());
        }
        Some(named)
    }
}

/// What a step says under a name. `number` is one, a name that begins with a capital says the same in small
/// letters and in large, and what is hung on an id with `&`, as on a query, is none of it.
fn one(name: &str, step: &str) -> Option<String> {
    let is_a_number = !step.is_empty() && step.bytes().all(|digit| digit.is_ascii_digit());
    match name {
        "number" => is_a_number.then(|| step.to_owned()),
        "id" => step
            .split('&')
            .next()
            .filter(|id| !id.is_empty())
            .map(str::to_owned),
        _ if name.starts_with(char::is_uppercase) => Some(step.to_lowercase()),
        _ => Some(step.to_owned()),
    }
}

fn in_braces(step: &'static str) -> Option<&'static str> {
    step.strip_prefix('{')?.strip_suffix('}')
}

/// Whether the host is the pattern's, `{site}` any one, and `{org}.atlassian.net` any under that.
fn is_host(pattern: &'static str, given: &Given, named: &mut Named) -> Option<()> {
    if let Some(name) = in_braces(pattern) {
        named.insert(name, given.host.clone());
        return Some(());
    }
    let Some(rest) = pattern.strip_prefix('{') else {
        return (given.host == pattern).then_some(());
    };
    let (name, under) = rest.split_once('}')?;
    let first = given.host.strip_suffix(under)?;
    named.insert(name, first.to_owned());
    Some(())
}

fn filled(pattern: &str, named: &Named) -> String {
    named
        .iter()
        .fold(pattern.to_owned(), |filled, (name, said)| {
            filled.replace(&format!("{{{name}}}"), said)
        })
}

/// A name as an address has it, in words.
fn words(slug: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(slug.len());
    let mut left = slug.as_bytes();
    while let Some((&byte, rest)) = left.split_first() {
        let escaped = (byte == b'%').then(|| escaped(rest.get(..2))).flatten();
        bytes.push(escaped.unwrap_or(byte));
        left = match escaped {
            Some(_) => rest.get(2..).unwrap_or_default(),
            None => rest,
        };
    }
    let said = String::from_utf8_lossy(&bytes).replace(['-', '_', '+'], " ");
    let said: Vec<&str> = said.split_whitespace().collect();
    (!said.is_empty()).then(|| said.join(" "))
}

/// Notion has a page's name and its number in one step, and its number alone names it, whichever site of
/// theirs it is shown at.
fn of_notion(given: &Given) -> Option<OfAService> {
    let site = given.host.as_str();
    let is_theirs = matches!(site, "notion.so" | "notion.com" | "app.notion.com");
    let is_notion = is_theirs || site.ends_with(".notion.site");
    let last = is_notion.then(|| given.steps.last()).flatten()?;
    let named = last.len().checked_sub(32)?;
    let (name, id) = last.split_at_checked(named)?;
    let is_a_number = id.bytes().all(|digit| digit.is_ascii_hexdigit());
    let is_apart = name.is_empty() || name.ends_with('-');
    let is_an_id = is_a_number && is_apart;
    if !is_an_id {
        return None;
    }
    let is = match is_theirs {
        true => format!("{WEB}notion.so/{}", id.to_lowercase()),
        false => format!("{WEB}{}/{}", given.host, id.to_lowercase()),
    };
    Some((is, "Notion".to_owned(), words(name), false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::address_of;

    fn read(address: &str) -> Result<Known, Not> {
        known(address, |form| [form.len() as u8; 32])
    }

    fn path(address: &str) -> String {
        read(address).map_or_else(|not| format!("{not:?}"), |known| known.path)
    }

    #[test]
    fn whatever_people_copy_of_a_thing_is_that_one_thing() {
        let long = format!("https://www.figma.com/design/AbC/{}", "a-title-".repeat(38));
        let alike: [(&str, &[&str]); 19] = [
            (
                "https:/app.example.org",
                &[
                    "https://app.example.org/#/",
                    "https://app.example.org/#!",
                    "https://app.example.org/?/",
                    "https://app.example.org/#top",
                ],
            ),
            (
                "https:/example.org/#!about",
                &[
                    "https://example.org/#!about",
                    "https://example.org/#!about/",
                ],
            ),
            (
                "https:/figma.com/design/AbC",
                &[
                    "https://www.figma.com/design/AbC/Landing-page?node-id=0-1",
                    "https://figma.com/file/AbC",
                    "https://www.figma.com/proto/AbC",
                    &long,
                ],
            ),
            (
                "https:/github.com/acme/shop/issues/7",
                &[
                    "https://github.com/Acme/Shop/pull/7/files#r12",
                    "https://github.com/acme/shop/issues/7",
                ],
            ),
            (
                "https:/ko.wikipedia.org/wiki/한글",
                &[
                    "https://ko.wikipedia.org/wiki/%ED%95%9C%EA%B8%80",
                    "https://ko.wikipedia.org/wiki/한글",
                ],
            ),
            (
                "https:/web.archive.org/web/2026/https:/example.org/a",
                &["https://web.archive.org/web/2026/https://example.org/a"],
            ),
            (
                "https:/example.org/a%2Fb/~mina",
                &["https://Example.org:443/a%2fb/%7Emina/?utm_source=x#top"],
            ),
            (
                "https:/example.org/login?next=https:/shop.example.org",
                &["https://example.org/login?next=https://shop.example.org/"],
            ),
            (
                "https:/app.example.org/#/orders/7",
                &[
                    "https://app.example.org/#/orders/7",
                    "https://app.example.org#/orders/7",
                ],
            ),
            (
                "https:/example.org/a?x=1",
                &["https://example.org/a/?x=1", "https://example.org/a?x=1"],
            ),
            (
                "https:/example.org/?x=1",
                &["https://example.org?x=1", "https://example.org/?x=1"],
            ),
            (
                "https:/example.org/b?c=%23&d",
                &["https://example.org/a/.././%2e/b?c=%23&fbclid=9&d"],
            ),
            (
                "https:/gitlab.acme.org/shop/front/-/issues/7",
                &["https://GitLab.acme.org/shop/front/-/issues/7/designs?tab=all"],
            ),
            (
                "https:/docs.google.com/document/d/1aB",
                &[
                    "https://docs.google.com/document/d/1aB/edit?tab=t.0#heading=h.3",
                    "https://docs.google.com/document/u/1/d/1aB/preview",
                ],
            ),
            (
                "https:/docs.google.com/document/d/e/2PACX/pub",
                &["https://docs.google.com/document/d/e/2PACX/pub?embedded=true"],
            ),
            (
                "https:/youtube.com/watch?v=dQ_4",
                &[
                    "https://youtu.be/dQ_4?si=9aB&t=90",
                    "https://youtu.be/dQ_4&t=90",
                    "https://www.youtube.com/watch?t=90&v=dQ_4",
                    "https://m.youtube.com/watch?v=dQ_4",
                ],
            ),
            (
                "https:/notion.so/0123456789abcdef0123456789abcdef",
                &[
                    "https://www.notion.so/acme/Plan-for-May-0123456789abcdef0123456789abcdef?pvs=4",
                    "https://notion.so/0123456789ABCDEF0123456789abcdef",
                ],
            ),
            (
                "https:/xn--mnchen-3ya.example.org/%C2%85",
                &["https://MÜNCHEN.example.org/%c2%85"],
            ),
            (
                "https:/example.org/%FF%ED%95한",
                &["https://example.org/%ff%ed%95%ed%95%9c"],
            ),
        ];
        for (is, pasted) in alike {
            for address in pasted {
                assert_eq!(path(address), is, "{address}");
            }
        }
    }

    #[test]
    fn a_form_no_app_opens_a_view_at_is_a_hash_and_leads_back_nowhere() {
        let long = format!("https://example.org/{}", "a".repeat(200));
        let climbs = "https://example.org/save?to=https://shop.example.org/../orders";
        for address in [long.as_str(), climbs] {
            let known = read(address).unwrap();
            let hash = known.path.strip_prefix("https:/example.org/#").unwrap();
            assert_eq!((hash.len(), known.is_a_hash), (64, true), "{address}");
            assert_eq!(address_of(&known.path), None);
            assert_eq!(known.opens, address);
        }
    }

    #[test]
    fn a_link_leads_back_to_its_own_thing() {
        for service in SERVICES {
            let names = ["key", "id", "org", "team", "kind", "view", "project"];
            let mut named: Named = names.map(|name| (name, format!("{name}1"))).into();
            named.insert("site", "git.example.org".to_owned());
            named.insert("number", "7".to_owned());
            named.insert("Owner", "acme".to_owned());
            named.insert("Repo", "shop".to_owned());
            let address = filled(service.is, &named);
            assert!(!address.contains('{'), "{address} leaves a name open");
            let first = read(&address).unwrap();
            let again = read(&address_of(&first.path).unwrap()).unwrap();
            assert_eq!(first.path, again.path);
            assert_eq!(first.path, path_of(&address));
            assert_eq!(first.read_at.is_some(), service.is_read, "{address}");
        }
        for address in [
            "https://web.example.org/save/https://shop.example.org/bread",
            "https://example.org/빵?q=호밀",
            "https://example.org/a%2fb%7Ec 100%",
            "https://example.org?x=1",
            "https://app.example.org#!/orders",
        ] {
            let first = read(address).unwrap();
            let again = read(&address_of(&first.path).unwrap()).unwrap();
            assert_eq!(again.path, first.path, "{address}");
        }
    }

    #[test]
    fn whatever_an_address_holds_its_link_leads_back_to_it() {
        let places = [
            "example.org",
            "www.org",
            "www.www.example.org:443:443",
            "WWW.Example.org/a//b/../c/",
            "example.org/100%%341/a%C2%A0",
            "github.com/acme/shop/pull/7",
            "figma.com/design/AbC/Landing-page",
            "youtube.com/watch",
            "youtu.be/dQ_4&t=90",
        ];
        let queries = [
            "",
            "?",
            "?/",
            "?&",
            "?//a",
            "?x=1&/",
            "?x=%&y=/&z=\u{3000}",
            "?fbclid/",
            "?utm_source/=a&b/",
            "?v=/",
            "?v=a//b/&c/",
        ];
        let spots = [
            "", "#", "#/", "#//", "#!", "#!/", "#!about", "#!/a/", "#/a//b", "#/?x=/", "#top",
        ];
        for place in places {
            for query in queries {
                for spot in spots {
                    let address = format!("https://{place}{query}{spot}");
                    let path = read(&address).unwrap().path;
                    let back = address_of(&path).unwrap_or_default();
                    let again = read(&back).map(|known| known.path);
                    assert_eq!(again, Ok(path), "{address} leads to {back}");
                }
            }
        }
    }

    #[test]
    fn what_a_service_reads_is_what_feeds_reads_there() {
        for service in SERVICES.iter().filter(|service| service.is_read) {
            let named = [
                ("Owner", "acme"),
                ("Repo", "shop"),
                ("project", "shop/front"),
                ("number", "7"),
                ("id", "aB3"),
            ];
            let named = named.map(|(name, said)| (name, said.to_owned())).into();
            let address = filled(service.is, &named);
            assert!(crate::services::known(&address).is_some(), "{address}");
        }
    }

    #[test]
    fn an_address_says_what_its_thing_is_called_where_it_does() {
        let called = |address: &str| read(address).unwrap().called;
        let names = [
            (
                "https://www.figma.com/design/AbC123/Landing-page%2C-desktop",
                "Landing page, desktop",
            ),
            (
                "https://linear.app/acme/issue/SHOP-7/fix-the-oven",
                "SHOP-7 fix the oven",
            ),
            ("https://github.com/acme/shop/pull/7", "acme/shop 7"),
            (
                "https://www.notion.so/Plan-for-May-0123456789abcdef0123456789abcdef",
                "Plan for May",
            ),
        ];
        for (address, name) in names {
            assert_eq!(called(address).as_deref(), Some(name));
        }
        assert_eq!(called("https://www.figma.com/design/AbC123"), None);
        assert_eq!(called("https://example.org/bread"), None);
    }

    #[test]
    fn a_key_and_a_place_that_is_not_of_the_web_are_no_thing() {
        let not = [
            ("http://example.org", Not::OfTheWeb),
            ("https://", Not::OfTheWeb),
            ("https://an example.org", Not::OfTheWeb),
            ("duck://harbor-0a1b2c3d/task/7", Not::OfTheWeb),
            ("https://mina:word@example.org/orders", Not::Open),
            ("https://example.org/orders?api_key=3f9a", Not::Open),
            ("https://app.example.org/#/orders?token=3f9a", Not::Open),
            ("https://app.example.org/#access_token=3f9a", Not::Open),
        ];
        for (address, why) in not {
            assert_eq!(read(address), Err(why), "{address}");
        }
    }
}
