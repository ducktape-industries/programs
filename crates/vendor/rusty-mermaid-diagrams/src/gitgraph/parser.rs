use crate::common::error::{ParseError, ParseErrorKind};
use crate::common::tokens::{line_ends, read_or_stop, rest_of_line, skip};
use winnow::prelude::*;

use super::ir::*;

pub fn parse(input: &str) -> Result<GitGraph, ParseError> {
    let mut rest = input;
    parse_gitgraph(&mut rest).map_err(|_| {
        let offset = input.len() - rest.len();
        ParseError::new(ParseErrorKind::UnexpectedToken, offset..offset, input)
    })
}

fn parse_gitgraph(input: &mut &str) -> ModalResult<GitGraph> {
    skip.parse_next(input)?;
    "gitGraph".parse_next(input)?;

    let mut graph = GitGraph::new();

    // Optional direction
    skip_horizontal_ws(input);
    if input.starts_with("LR") {
        *input = &input[2..];
        graph.direction = GitDirection::LR;
    } else if input.starts_with("TB") {
        *input = &input[2..];
        graph.direction = GitDirection::TB;
    } else if input.starts_with("BT") {
        *input = &input[2..];
        graph.direction = GitDirection::BT;
    }
    skip_horizontal_ws(input);
    if input.starts_with(':') {
        *input = &input[1..];
    }

    loop {
        skip.parse_next(input)?;
        if input.is_empty() {
            break;
        }

        read_or_stop(input, |input| {
            let line = rest_of_line(input);
            // The title mermaid reads here is drawn by neither
            if line.starts_with("title") {
                return Ok(true);
            }
            let statement = parse_statement(line);
            let read = statement.is_some();
            graph.statements.extend(statement);
            Ok(read)
        })?;
    }

    Ok(graph)
}

/// Parse a commit, a branch, a checkout, a merge or a cherry-pick; `None` where a word or an option of
/// it is none mermaid has.
fn parse_statement(line: &str) -> Option<GitStatement> {
    let (word, rest) = line.split_at(line.find(char::is_whitespace).unwrap_or(line.len()));
    match word {
        "commit" => {
            let options = Options::read(rest, &["id", "msg", "tag", "type"])?;
            Some(GitStatement::Commit {
                id: options.get("id"),
                tag: options.all("tag"),
                commit_type: options.commit_type()?,
            })
        }
        "branch" => {
            let (name, rest) = branch_name(rest)?;
            let order = Options::read(rest, &["order"])?.get("order");
            Some(GitStatement::Branch {
                name,
                order: order.map(|order| order.parse()).transpose().ok()?,
            })
        }
        "checkout" | "switch" => {
            let (name, rest) = branch_name(rest)?;
            line_ends(rest).then_some(GitStatement::Checkout(name))
        }
        "merge" => {
            let (branch, rest) = branch_name(rest)?;
            let options = Options::read(rest, &["id", "tag", "type"])?;
            Some(GitStatement::Merge {
                branch,
                id: options.get("id"),
                tag: options.all("tag"),
                commit_type: options.commit_type()?,
            })
        }
        "cherry-pick" => {
            let options = Options::read(rest, &["id", "tag", "parent"])?;
            Some(GitStatement::CherryPick {
                id: options.get("id")?,
                tag: options.all("tag"),
            })
        }
        _ => None,
    }
}

/// A word, or what stands between quotes, and what follows it.
fn value(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start();
    for quote in ['"', '\''] {
        if let Some(quoted) = s.strip_prefix(quote) {
            return quoted.split_once(quote);
        }
    }
    let (word, rest) = s.split_at(s.find(char::is_whitespace).unwrap_or(s.len()));
    (!word.is_empty()).then_some((word, rest))
}

/// A branch's name, between quotes where it holds spaces, and what follows it.
fn branch_name(s: &str) -> Option<(String, &str)> {
    value(s).map(|(name, rest)| (name.to_string(), rest))
}

/// What follows a statement: `id: "a" tag: "b"`.
struct Options<'l>(Vec<(&'l str, &'l str)>);

impl<'l> Options<'l> {
    /// Read them all, each a key of `keys`; words between quotes alone are the commit's message.
    fn read(mut rest: &'l str, keys: &[&str]) -> Option<Self> {
        let mut options = Vec::new();
        while !line_ends(rest) {
            rest = rest.trim_start();
            let (key, after) = if rest.starts_with(['"', '\'']) {
                ("msg", rest)
            } else {
                rest.split_once(':')?
            };
            let key = key.trim_end();
            if !keys.contains(&key) {
                return None;
            }
            let (value, after) = value(after)?;
            options.push((key, value));
            rest = after;
        }
        Some(Self(options))
    }

    fn get(&self, key: &str) -> Option<String> {
        let option = self.0.iter().find(|(held, _)| *held == key);
        option.map(|(_, value)| value.to_string())
    }

    /// What a key says each time it stands, in one line.
    fn all(&self, key: &str) -> Option<String> {
        let held = self.0.iter().filter(|(held, _)| *held == key);
        let values: Vec<&str> = held.map(|(_, value)| *value).collect();
        (!values.is_empty()).then(|| values.join(", "))
    }

    fn commit_type(&self) -> Option<CommitType> {
        match self.get("type").as_deref() {
            None | Some("NORMAL") => Some(CommitType::Normal),
            Some("REVERSE") => Some(CommitType::Reverse),
            Some("HIGHLIGHT") => Some(CommitType::Highlight),
            Some(_) => None,
        }
    }
}

fn skip_horizontal_ws(input: &mut &str) {
    *input = input.trim_start_matches(|c: char| c == ' ' || c == '\t');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic() {
        let g = parse("gitGraph\n    commit\n    commit\n    commit").unwrap();
        assert_eq!(g.statements.len(), 3);
        assert!(matches!(g.statements[0], GitStatement::Commit { .. }));
    }

    #[test]
    fn parse_commit_with_id_and_tag() {
        let g = parse("gitGraph\n    commit id: \"abc\" tag: \"v1.0\"").unwrap();
        if let GitStatement::Commit { id, tag, .. } = &g.statements[0] {
            assert_eq!(id.as_deref(), Some("abc"));
            assert_eq!(tag.as_deref(), Some("v1.0"));
        } else {
            panic!("expected commit");
        }
    }

    #[test]
    fn parse_commit_type() {
        let g = parse("gitGraph\n    commit type: REVERSE\n    commit type: HIGHLIGHT").unwrap();
        if let GitStatement::Commit { commit_type, .. } = &g.statements[0] {
            assert_eq!(*commit_type, CommitType::Reverse);
        }
        if let GitStatement::Commit { commit_type, .. } = &g.statements[1] {
            assert_eq!(*commit_type, CommitType::Highlight);
        }
    }

    #[test]
    fn parse_branch_and_checkout() {
        let g = parse("gitGraph\n    commit\n    branch develop\n    checkout develop\n    commit")
            .unwrap();
        assert_eq!(g.statements.len(), 4);
        assert!(matches!(&g.statements[1], GitStatement::Branch { name, .. } if name == "develop"));
        assert!(matches!(&g.statements[2], GitStatement::Checkout(name) if name == "develop"));
    }

    #[test]
    fn parse_merge() {
        let g = parse("gitGraph\n    commit\n    branch feature\n    commit\n    checkout main\n    merge feature tag: \"v2.0\"").unwrap();
        if let GitStatement::Merge { branch, tag, .. } = &g.statements[4] {
            assert_eq!(branch, "feature");
            assert_eq!(tag.as_deref(), Some("v2.0"));
        } else {
            panic!("expected merge");
        }
    }

    #[test]
    fn parse_cherry_pick() {
        let g =
            parse("gitGraph\n    commit id: \"abc\"\n    branch dev\n    cherry-pick id: \"abc\"")
                .unwrap();
        if let GitStatement::CherryPick { id, .. } = &g.statements[2] {
            assert_eq!(id, "abc");
        } else {
            panic!("expected cherry-pick");
        }
    }

    #[test]
    fn parse_switch_alias() {
        let g = parse("gitGraph\n    branch dev\n    switch main").unwrap();
        assert!(matches!(&g.statements[1], GitStatement::Checkout(name) if name == "main"));
    }

    #[test]
    fn parse_direction_tb() {
        let g = parse("gitGraph TB\n    commit").unwrap();
        assert_eq!(g.direction, GitDirection::TB);
    }

    #[test]
    fn parse_comments() {
        let g = parse("gitGraph\n    %% comment\n    commit").unwrap();
        assert_eq!(g.statements.len(), 1);
    }

    #[test]
    fn reject_empty() {
        assert!(parse("").is_err());
    }

    #[test]
    fn reject_wrong_header() {
        assert!(parse("gantt\n    title X").is_err());
    }
}
