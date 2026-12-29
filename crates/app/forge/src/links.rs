//! The code link, which names lines of a file at a commit.
use crate::{LineRead, Named, line_range, names_a_commit};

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

pub fn code_link(tail: &[String]) -> Option<CodeLink> {
    let (repo, rest) = crate::repo_in(tail)?;
    let [kind, commit, path @ .., lines] = rest else {
        return None;
    };
    let names_a_file = kind == "blob" && !path.is_empty();
    let (first, last) = line_range(lines)?;
    (names_a_commit(commit) && names_a_file).then(|| CodeLink {
        repo,
        commit: commit.clone(),
        path: path.join("/"),
        first,
        last,
    })
}

/// The path of the code link that opens one line.
pub(crate) fn code_path(repo: &str, commit: &str, path: &str, line: u64) -> Vec<String> {
    let line = format!("L{line}");
    let at = [commit]
        .into_iter()
        .chain(path.split('/'))
        .chain([line.as_str()]);
    let at = at.map(str::to_owned).collect();
    let word = "blob".to_owned();
    Named::Code { word, at }.path(repo)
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
    fn a_code_link_in_a_space_names_its_repository_by_two_segments() {
        let commit = "26607f522099476177a45a8058a93108fba5a84d";
        let link = code_link(&tail(&format!("~21/notes/blob/{commit}/src/lib.rs/L3")));
        assert_eq!(
            link.map(|link| (link.repo, link.path)),
            Some(("~21/notes".into(), "src/lib.rs".into()))
        );
    }
}
