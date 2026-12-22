use crate::CHANGE_KIND;
use crate::valid_repo_name;
use conversations_contract::Resource;

pub const NOTICE: &str = "change";

pub fn change_conversation(program: &str, repo: &str, n: u64) -> Resource {
    Resource::new(program, CHANGE_KIND, &change_id(repo, n))
}

pub fn change_named(kind: &str, id: &str) -> Option<(String, u64)> {
    let names_a_change = kind == CHANGE_KIND;
    if !names_a_change {
        return None;
    }
    let (repo, n) = id.rsplit_once(':')?;
    if !valid_repo_name(repo) {
        return None;
    }
    Some((repo.to_owned(), n.parse().ok()?))
}

pub fn change_id(repo: &str, n: u64) -> String {
    format!("{repo}:{n}")
}
