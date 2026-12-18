//! A forge link's line range, a final `L<a>` or `L<a>-L<b>` segment after a file's path, the code
//! link that names lines of a file at a commit, the change a change link names and the path forge
//! names a change by.

use crate::LineRead;

/// Lines of a file at a commit: `<repo>/blob/<commit>/<path>/L<first>-L<last>`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CodeLink {
    pub repo: String,
    pub commit: String,
    pub path: String,
    pub first: u64,
    pub last: u64,
}

impl CodeLink {
    pub fn read(&self) -> LineRead {
        LineRead {
            repo: self.repo.clone(),
            at: self.commit.clone(),
            path: self.path.clone().into_bytes(),
            first: self.first,
            last: self.last,
        }
    }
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

pub fn code_link(tail: &[String]) -> Option<CodeLink> {
    let (repo, rest) = crate::repo_in(tail)?;
    let [kind, commit, path @ .., lines] = rest else {
        return None;
    };
    let names_a_commit = matches!(commit.len(), 40 | 64)
        && commit
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    let names_a_file = kind == "blob" && !path.is_empty();
    let (first, last) = line_range(lines)?;
    (names_a_commit && names_a_file).then(|| CodeLink {
        repo,
        commit: commit.clone(),
        path: path.join("/"),
        first,
        last,
    })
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

pub fn change_path(repo: &str, n: u64) -> Vec<String> {
    crate::repo_segments(repo)
        .into_iter()
        .map(str::to_owned)
        .chain([crate::CHANGE_KIND.to_owned(), n.to_string()])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tail(link: &str) -> Vec<String> {
        link.split('/').map(str::to_owned).collect()
    }

    #[test]
    fn a_line_or_a_range_of_lines_reads_and_anything_else_does_not() {
        assert_eq!(line_range("L120"), Some((120, 120)));
        assert_eq!(line_range("L120-L148"), Some((120, 148)));
        for not_lines in [
            "L0",
            "L148-L120",
            "120",
            "L+1",
            "L",
            "L1-",
            "L1-2",
            "lib.rs",
        ] {
            assert_eq!(line_range(not_lines), None, "{not_lines}");
        }
    }

    #[test]
    fn a_code_link_names_a_full_commit_a_path_and_lines() {
        let commit = "26607f522099476177a45a8058a93108fba5a84d";
        let link = code_link(&tail(&format!("programs/blob/{commit}/src/lib.rs/L3-L9")));
        assert_eq!(
            link,
            Some(CodeLink {
                repo: "programs".into(),
                commit: commit.into(),
                path: "src/lib.rs".into(),
                first: 3,
                last: 9,
            })
        );
        assert_eq!(code_link(&tail("programs/blob/dev/src/lib.rs/L3")), None);
        assert_eq!(
            code_link(&tail(&format!("programs/tree/{commit}/src/L3"))),
            None
        );
        assert_eq!(
            code_link(&tail(&format!("programs/blob/{commit}/L3"))),
            None
        );
        assert_eq!(
            code_link(&tail(&format!("programs/blob/{commit}/src/lib.rs"))),
            None
        );
    }

    #[test]
    fn a_change_link_names_its_repo_and_number() {
        let programs_1524 = Some(("programs".to_owned(), 1524));
        assert_eq!(change_link(&tail("programs/1524")), programs_1524);
        assert_eq!(change_link(&tail("programs/change/1524")), programs_1524);
        assert_eq!(change_link(&change_path("programs", 1524)), programs_1524);
        for not_a_change in ["programs/changes/1524", "programs/change/x", "programs"] {
            assert_eq!(change_link(&tail(not_a_change)), None, "{not_a_change}");
        }
    }

    #[test]
    fn a_repository_in_a_space_is_two_segments_of_a_link() {
        let commit = "26607f522099476177a45a8058a93108fba5a84d";
        let link = code_link(&tail(&format!("~21/notes/blob/{commit}/src/lib.rs/L3")));
        assert_eq!(
            link.map(|link| (link.repo, link.path)),
            Some(("~21/notes".into(), "src/lib.rs".into()))
        );
        let notes_4 = Some(("~21/notes".to_owned(), 4));
        assert_eq!(change_link(&tail("~21/notes/4")), notes_4);
        assert_eq!(change_link(&change_path("~21/notes", 4)), notes_4);
        assert_eq!(change_path("~21/notes", 4), ["~21", "notes", "change", "4"]);
    }
}
