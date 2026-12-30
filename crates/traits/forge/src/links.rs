//! What a change and a commit are named by, in the path of a link and as the things the program that
//! keeps the code describes. People's messages hold such links, so whichever program fills the role
//! reads them.

pub const CHANGE_KIND: &str = "change";
pub const COMMIT_KIND: &str = "commit";

/// The kind of a part of a change: a review by its number.
pub const REVIEW_KIND: &str = "review";

/// A change by its repository and its number, and the message of its conversation a link names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeLinked {
    pub repo: String,
    pub n: u64,
    pub message: Option<u64>,
}

impl ChangeLinked {
    /// Of `<repo>/change/<n>` or `<repo>/<n>`, and of `<repo>/change/<n>/<message>`.
    pub fn read(path: &[String]) -> Option<ChangeLinked> {
        let (repo, below) = repo_in(path)?;
        let (n, message) = change_below(below)?;
        Some(ChangeLinked { repo, n, message })
    }
}

/// The repository a path begins with and what follows, unchecked for whether one may be called so: a
/// name takes two segments in an account's own space, `~21/app`.
pub fn repo_in(path: &[String]) -> Option<(String, &[String])> {
    let (first, rest) = path.split_first()?;
    if !first.starts_with('~') {
        return Some((first.clone(), rest));
    }
    let (name, rest) = rest.split_first()?;
    Some((format!("{first}/{name}"), rest))
}

/// The change a path below its repository names, and the message of its conversation.
pub fn change_below(path: &[String]) -> Option<(u64, Option<u64>)> {
    let number = |segment: &String| segment.parse::<u64>().ok();
    match path {
        [n] => Some((number(n)?, None)),
        [kind, n] if kind == CHANGE_KIND => Some((number(n)?, None)),
        [kind, n, message] if kind == CHANGE_KIND => Some((number(n)?, Some(number(message)?))),
        _ => None,
    }
}

/// The change a link's path leads to, and not to a message of its conversation.
pub fn change_link(path: &[String]) -> Option<(String, u64)> {
    let change = ChangeLinked::read(path)?;
    let leads_to_it = change.message.is_none();
    leads_to_it.then_some((change.repo, change.n))
}

/// A change's id, at the kind `CHANGE_KIND`.
pub fn change_id(repo: &str, n: u64) -> String {
    format!("{repo}:{n}")
}

/// A commit's id, at the kind `COMMIT_KIND`: described as a thing, its title is the first line of its
/// message, as a review's is of its words.
pub fn commit_id(repo: &str, commit: &str) -> String {
    format!("{repo}:{commit}")
}
