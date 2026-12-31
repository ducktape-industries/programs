//! Who publishes the Ducktape a network's people run: one site, which the network's owners name in the
//! profile and which is ours until they do, and each address under it that a program, a view or a guide
//! leads somebody to. It stands in commands people paste into a shell, so nothing in it speaks to one.
use program::within::ask_where_known;
use program::{Error, QueryCtx, unexpected_reply, wrong_state};
use serde::{Deserialize, Serialize};

use crate::ask::Entries;
use crate::{NAME, Op, Query, Reply, Value};

pub const PUBLISHER: &str = "publisher";

pub const UNLESS_NAMED: &str = "https://ducktape.industries";

const HTTPS: &str = "https://";

/// The site of whoever publishes the Ducktape this network's people run, as its profile answers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Publisher(String);

impl Publisher {
    pub fn asked() -> Entries {
        Entries {
            names: vec![PUBLISHER.to_owned()],
        }
    }

    pub fn answered(entries: Vec<Option<Value>>) -> Result<Publisher, Error> {
        match entries.into_iter().next().flatten() {
            None => Ok(Publisher::unless_named()),
            Some(Value::Text(site)) if is_a_publishers_site(&site) => Ok(Publisher(site)),
            Some(other) => Err(wrong_state(format!(
                "this network's profile names no site as its {PUBLISHER}, but {other:?}: one of its owners sets the entry anew"
            ))),
        }
    }

    pub fn unless_named() -> Publisher {
        Publisher(UNLESS_NAMED.to_owned())
    }

    pub fn download(&self) -> String {
        self.under("download")
    }

    pub fn join_script(&self) -> String {
        self.under("join")
    }

    pub fn release(&self) -> String {
        self.under("ducktape/release.json")
    }

    pub fn compute_guide(&self) -> String {
        self.under("start.html#compute")
    }

    pub fn git_guide(&self) -> String {
        self.under("docs/git")
    }

    pub fn computers_guide(&self) -> String {
        self.under("docs/computers")
    }

    fn under(&self, path: &str) -> String {
        format!("{}/{path}", self.0)
    }
}

pub fn is_a_publishers_site(site: &str) -> bool {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || ".-_~%:/".contains(letter);
    let after = site.strip_prefix(HTTPS).unwrap_or_default();
    let has_a_host = after.starts_with(|first: char| first.is_ascii_alphanumeric());
    has_a_host && !after.ends_with('/') && after.chars().all(is_plain)
}

pub fn publisher(ctx: &QueryCtx) -> Result<Publisher, Error> {
    match ask_where_known::<Op>(ctx, &Query::from(Publisher::asked()))? {
        None => Ok(Publisher::unless_named()),
        Some(Reply::Entries(entries)) => Publisher::answered(entries),
        Some(other) => Err(unexpected_reply(NAME, "Entries", &other)),
    }
}

#[cfg(test)]
mod tests;
