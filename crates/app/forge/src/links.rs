//! A forge link's line range, a final `L<a>` or `L<a>-L<b>` segment after a file's path, the code
//! link that names lines of a file at a commit, the change or check a link names and the paths forge
//! names them by.
use crate::LineRead;
#[cfg(test)]
pub(crate) use forge_contract::{
    CheckLink, change_link, change_message_link, change_path, check_link,
};
pub(crate) use forge_contract::{line_range, names_a_commit};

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

pub fn check_path(repo: &str, commit: &str, context: &str) -> Vec<String> {
    let context = context.split('/').filter(|segment| !segment.is_empty());
    crate::repo_segments(repo)
        .into_iter()
        .chain(["commit", commit, "check"])
        .chain(context)
        .map(str::to_owned)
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
    fn a_number_after_a_changes_path_names_a_message_of_its_conversation() {
        let said = |link: &str| change_message_link(&tail(link));
        let in_programs = Some(("programs".to_owned(), 1524, 7));
        assert_eq!(said("programs/change/1524/7"), in_programs);
        assert_eq!(
            said("~21/notes/change/4/7"),
            Some(("~21/notes".to_owned(), 4, 7))
        );
        for no_message in [
            "programs/change/1524",
            "programs/1524/7",
            "programs/change/1524/x",
        ] {
            assert_eq!(said(no_message), None, "{no_message}");
        }
    }

    #[test]
    fn a_check_link_names_its_repo_commit_and_context_and_is_the_path_forge_mints() {
        let commit = "26607f522099476177a45a8058a93108fba5a84d";
        for (repo, context) in [("programs", "stable#testflight"), ("~21/notes", "ci/test")] {
            let named = check_link(&check_path(repo, commit, context));
            let check = CheckLink {
                repo: repo.into(),
                commit: commit.into(),
                context: context.into(),
            };
            assert_eq!(named, Some(check));
        }
        for not_a_check in [
            format!("programs/commit/{commit}"),
            format!("programs/commit/{commit}/check"),
            "programs/commit/main/check/tests".to_owned(),
        ] {
            assert_eq!(check_link(&tail(&not_a_check)), None, "{not_a_check}");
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
