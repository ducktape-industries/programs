const COMMIT_KIND: &str = "commit";

/// A check on a commit: `<repo>/commit/<commit>/check/<context>`, where forge announces its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckLink {
    pub repo: String,
    pub commit: String,
    pub context: String,
}

pub fn names_a_commit(segment: &str) -> bool {
    let digit = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    matches!(segment.len(), 40 | 64) && segment.bytes().all(digit)
}

pub fn line_range(segment: &str) -> Option<(u64, u64)> {
    let line = |part: &str| {
        let digits = part.strip_prefix('L')?;
        let only_digits = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
        only_digits
            .then(|| digits.parse::<u64>().ok())
            .flatten()
            .filter(|line| *line >= 1)
    };
    let (first, last) = segment.split_once('-').unwrap_or((segment, segment));
    let (first, last) = (line(first)?, line(last)?);
    (first <= last).then_some((first, last))
}

pub fn change_link(tail: &[String]) -> Option<(String, u64)> {
    let (repo, rest) = crate::repo_in(tail)?;
    let number = match rest {
        [number] => number,
        [kind, number] if kind == crate::CHANGE_KIND => number,
        _ => return None,
    };
    Some((repo, number.parse().ok()?))
}

/// A message of a change's conversation: its number there, last after the change's own path.
pub fn change_message_link(tail: &[String]) -> Option<(String, u64, u64)> {
    let (seq, change) = tail.split_last()?;
    let (repo, rest) = crate::repo_in(change)?;
    match rest {
        [kind, number] if kind == crate::CHANGE_KIND => {
            Some((repo, number.parse().ok()?, seq.parse().ok()?))
        }
        _ => None,
    }
}

pub fn change_path(repo: &str, n: u64) -> Vec<String> {
    crate::repo_segments(repo)
        .into_iter()
        .map(str::to_owned)
        .chain([crate::CHANGE_KIND.to_owned(), n.to_string()])
        .collect()
}

/// What a change is called on a line of its own, as its view's title and the lists that hold it are.
pub fn change_title(repo: &str, n: u64, title: &str) -> String {
    format!("{repo} · #{n} {title}")
}

pub fn commit_link(tail: &[String]) -> Option<(String, String)> {
    let (repo, rest) = crate::repo_in(tail)?;
    let [kind, commit] = rest else {
        return None;
    };
    (kind == COMMIT_KIND && names_a_commit(commit)).then(|| (repo, commit.clone()))
}

pub fn commit_path(repo: &str, commit: &str) -> Vec<String> {
    crate::repo_segments(repo)
        .into_iter()
        .chain([COMMIT_KIND, commit])
        .map(str::to_owned)
        .collect()
}

pub fn check_link(tail: &[String]) -> Option<CheckLink> {
    let (repo, rest) = crate::repo_in(tail)?;
    let [kind, commit, checked, context @ ..] = rest else {
        return None;
    };
    let names_a_check = kind == COMMIT_KIND && checked == "check" && !context.is_empty();
    (names_a_check && names_a_commit(commit)).then(|| CheckLink {
        repo,
        commit: commit.clone(),
        context: context.join("/"),
    })
}
