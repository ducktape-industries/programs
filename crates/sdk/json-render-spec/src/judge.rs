//! Whether a whole spec draws what its author means: its words by the catalog, and what it asks by the
//! schema of each program it asks. A program that takes one in judges it here, whatever it keeps it for.
use std::collections::BTreeMap;

use borsh_json::Interface;

use crate::catalog::{Issue, check};
use crate::queries::{misfit, named};
use crate::spec::read_whole;

/// What is wrong with a spec that `author` writes. `interface_of` answers the interface of a program, or
/// why there is none to judge a question by. Nothing is asked: what its author may not read, a reader may.
pub fn judge(
    source: &str,
    author: Option<u64>,
    interface_of: impl Fn(&str) -> Result<Interface, String>,
) -> Vec<Issue> {
    let mut issues = check(source);
    let Ok(spec) = read_whole(source) else {
        return issues;
    };
    let mut interfaces: BTreeMap<&str, Result<Interface, String>> = BTreeMap::new();
    for (path, question) in &spec.queries {
        let Ok(question) = question else {
            continue;
        };
        let interface = interfaces.entry(&question.program);
        let why = match interface.or_insert_with(|| interface_of(&question.program)) {
            Ok(interface) => misfit(&spec, path, question, interface, author),
            Err(why) => Some(why.clone()),
        };
        issues.extend(why.map(|why| Issue {
            element: String::new(),
            message: named(path, &why),
        }));
    }
    issues
}
