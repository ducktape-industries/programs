//! What a link into forge names. `Named` is every kind of place one leads to, read off its path here
//! alone: forge announces at, labels and ends a wait at these, and its view opens these, each by a
//! match over all of them.
const COMMIT_KIND: &str = "commit";
const CHECK: &str = "check";
const REF: &str = "ref";
const REFS: &str = "refs";
const BLOB: &str = "blob";
const TREE: &str = "tree";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Named {
    /// `<repo>`
    Repository,
    /// `<repo>/change/<n>`, and `<repo>/<n>` as people write it.
    Change { n: u64 },
    /// `<repo>/change/<n>/<seq>`: a message of the change's conversation.
    Message { n: u64, seq: u64 },
    /// `<repo>/commit/<commit>`
    Commit { commit: String },
    /// `<repo>/commit/<commit>/check/<context>`
    Check { commit: String, context: String },
    /// `<repo>/ref/<name>`: a branch, a tag or another ref by its full name, held or not.
    Ref { name: String },
    /// `<repo>/ref`: every ref, or with `/refs/heads` or `/refs/tags` those of one kind.
    Refs { of: Option<RefKind> },
    /// `<repo>/blob/<at>` or `<repo>/tree/<at>`: a branch, a tag or a commit, then a path there.
    Code { word: String, at: Vec<String> },
    /// `<repo>/<path>`: a file or a folder of the default branch.
    Path { path: Vec<String> },
}

impl Named {
    /// The words a path below a repository begins with where it names no file by itself.
    pub const WORDS: [&str; 5] = [crate::CHANGE_KIND, COMMIT_KIND, REF, BLOB, TREE];

    pub fn read(tail: &[String]) -> Option<(String, Named)> {
        let (repo, below) = crate::repo_in(tail)?;
        Some((repo, Named::below(below)))
    }

    /// What the part of a link's path after the repository names.
    pub fn below(path: &[String]) -> Named {
        let words: Vec<&str> = path.iter().map(String::as_str).collect();
        let read = match words.as_slice() {
            [] => Some(Named::Repository),
            [n] | [crate::CHANGE_KIND, n] if number(n).is_some() => {
                number(n).map(|n| Named::Change { n })
            }
            [crate::CHANGE_KIND, n, seq] => number(n)
                .zip(number(seq))
                .map(|(n, seq)| Named::Message { n, seq }),
            [COMMIT_KIND, commit, on @ ..] if names_a_commit(commit) => on_a_commit(commit, on),
            [REF] | [REF, REFS] => Some(Named::Refs { of: None }),
            [REF, REFS, ..] => Some(a_ref(words[1..].join("/"))),
            [word @ (BLOB | TREE), _, ..] => Some(Named::Code {
                word: (*word).to_owned(),
                at: path[1..].to_vec(),
            }),
            _ => None,
        };
        read.unwrap_or_else(|| Named::Path {
            path: path.to_vec(),
        })
    }

    /// The one path forge names it by, which `read` reads back.
    pub fn path(&self, repo: &str) -> Vec<String> {
        let repo = crate::repo_segments(repo).into_iter().map(str::to_owned);
        repo.chain(self.below_repo()).collect()
    }

    /// The part of `path` after the repository, which `below` reads back.
    pub fn below_repo(&self) -> Vec<String> {
        match self {
            Named::Repository => Vec::new(),
            Named::Change { n } => vec![crate::CHANGE_KIND.to_owned(), n.to_string()],
            Named::Message { n, seq } => {
                vec![
                    crate::CHANGE_KIND.to_owned(),
                    n.to_string(),
                    seq.to_string(),
                ]
            }
            Named::Commit { commit } => vec![COMMIT_KIND.to_owned(), commit.clone()],
            Named::Check { commit, context } => segments([COMMIT_KIND, commit, CHECK, context]),
            Named::Ref { name } => segments([REF, name]),
            Named::Refs { of } => segments([REF, of.map_or("", RefKind::under)]),
            Named::Code { word, at } => [std::slice::from_ref(word), at.as_slice()].concat(),
            Named::Path { path } => path.clone(),
        }
    }
}

fn number(segment: &str) -> Option<u64> {
    segment.parse().ok()
}

fn on_a_commit(commit: &str, on: &[&str]) -> Option<Named> {
    let commit = commit.to_owned();
    match on {
        [] => Some(Named::Commit { commit }),
        [CHECK, context @ ..] if !context.is_empty() => Some(Named::Check {
            commit,
            context: context.join("/"),
        }),
        _ => None,
    }
}

fn a_ref(name: String) -> Named {
    let is_all_of = |kind: &RefKind| kind.under().strip_suffix('/') == Some(name.as_str());
    match RefKind::ALL.into_iter().find(is_all_of) {
        Some(kind) => Named::Refs { of: Some(kind) },
        None => Named::Ref { name },
    }
}

fn segments<const N: usize>(parts: [&str; N]) -> Vec<String> {
    let parts = parts.into_iter().flat_map(|part| part.split('/'));
    let named = parts.filter(|segment| !segment.is_empty());
    named.map(str::to_owned).collect()
}

/// The refs people know by a name of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
    Branch,
    Tag,
}

impl RefKind {
    const ALL: [RefKind; 2] = [RefKind::Branch, RefKind::Tag];

    pub const fn under(self) -> &'static str {
        match self {
            RefKind::Branch => "refs/heads/",
            RefKind::Tag => "refs/tags/",
        }
    }

    /// Which kind of ref a full name names, and what people call it.
    pub fn of(name: &str) -> Option<(RefKind, &str)> {
        let mut kinds = Self::ALL.into_iter();
        kinds.find_map(|kind| Some((kind, name.strip_prefix(kind.under())?)))
    }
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
    match Named::read(tail)? {
        (repo, Named::Change { n }) => Some((repo, n)),
        _ => None,
    }
}

pub fn change_path(repo: &str, n: u64) -> Vec<String> {
    Named::Change { n }.path(repo)
}

/// What a change is called on a line of its own, as its view's title and the lists that hold it are.
pub fn change_title(repo: &str, n: u64, title: &str) -> String {
    format!("{repo} · #{n} {title}")
}

pub fn commit_path(repo: &str, commit: &str) -> Vec<String> {
    let commit = commit.to_owned();
    Named::Commit { commit }.path(repo)
}

pub fn check_path(repo: &str, commit: &str, context: &str) -> Vec<String> {
    let (commit, context) = (commit.to_owned(), context.to_owned());
    Named::Check { commit, context }.path(repo)
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMIT: &str = "26607f522099476177a45a8058a93108fba5a84d";

    fn read(link: &str) -> Option<(String, Named)> {
        let tail: Vec<String> = link.split('/').map(str::to_owned).collect();
        Named::read(&tail)
    }

    fn a_ref(name: &str) -> Named {
        let name = name.to_owned();
        Named::Ref { name }
    }

    fn a_path(path: &str) -> Named {
        let path = path.split('/').map(str::to_owned).collect();
        Named::Path { path }
    }

    #[test]
    fn each_kind_is_read_back_from_the_path_it_is_named_by() {
        let commit = COMMIT.to_owned();
        let context = "ci/stable#testflight".to_owned();
        let kinds = [
            ("", Named::Repository),
            ("/change/1524", Named::Change { n: 1524 }),
            ("/change/1524/7", Named::Message { n: 1524, seq: 7 }),
            (
                "/commit/26607f522099476177a45a8058a93108fba5a84d",
                Named::Commit {
                    commit: commit.clone(),
                },
            ),
            (
                "/commit/26607f522099476177a45a8058a93108fba5a84d/check/ci/stable#testflight",
                Named::Check { commit, context },
            ),
            ("/ref/refs/tags/testflight", a_ref("refs/tags/testflight")),
            ("/ref/refs/heads/t-7/links", a_ref("refs/heads/t-7/links")),
            ("/ref/refs/notes/build", a_ref("refs/notes/build")),
            ("/ref", Named::Refs { of: None }),
            (
                "/ref/refs/heads",
                Named::Refs {
                    of: Some(RefKind::Branch),
                },
            ),
            (
                "/ref/refs/tags",
                Named::Refs {
                    of: Some(RefKind::Tag),
                },
            ),
            (
                "/tree/main/src",
                Named::Code {
                    word: "tree".into(),
                    at: vec!["main".into(), "src".into()],
                },
            ),
            ("/src/lib.rs", a_path("src/lib.rs")),
        ];
        for repo in ["programs", "~21/notes"] {
            for (below, named) in &kinds {
                let link = format!("{repo}{below}");
                assert_eq!(named.path(repo).join("/"), link);
                assert_eq!(read(&link), Some((repo.to_owned(), named.clone())));
            }
        }
        for (below, named) in &kinds {
            let word = below.split('/').nth(1).unwrap_or_default();
            let is_a_path = matches!(named, Named::Repository | Named::Path { .. });
            assert_eq!(Named::WORDS.contains(&word), !is_a_path, "{below}");
        }
    }

    #[test]
    fn a_change_is_named_by_its_number_alone_too() {
        let programs_1524 = Some(("programs".to_owned(), Named::Change { n: 1524 }));
        assert_eq!(read("programs/1524"), programs_1524);
        assert_eq!(read("programs/ref/refs"), read("programs/ref"));
    }

    #[test]
    fn what_only_begins_as_another_kind_is_a_path_of_the_default_branch() {
        for path in [
            "changes/1524",
            "change/x",
            "change/1524/x",
            "1524/7",
            "commit/main",
            "commit/main/check/tests",
            "commit/26607f522099476177a45a8058a93108fba5a84d/check",
            "ref/main",
            "tree",
        ] {
            let named = Some(("programs".to_owned(), a_path(path)));
            assert_eq!(read(&format!("programs/{path}")), named, "{path}");
        }
        assert_eq!(read(".hidden"), None);
    }

    #[test]
    fn a_branch_and_a_tag_are_known_by_what_people_call_them() {
        let branch = Some((RefKind::Branch, "t-7/links"));
        assert_eq!(RefKind::of("refs/heads/t-7/links"), branch);
        let tag = Some((RefKind::Tag, "testflight"));
        assert_eq!(RefKind::of("refs/tags/testflight"), tag);
        assert_eq!(RefKind::of("refs/notes/build"), None);
    }
}
