//! Which files forge_grep reads for the glob and exclude it is given, and what it says when the glob
//! names none of them.
use crate::common;
use common::*;

use forge::tool::{GrepArgs, ToolQuery};
use serde_json::{Value, json};

const REPO: &str = "orchard";

const ORCHARD: [&str; 5] = [
    "pick.sh",
    "press.py",
    "sheds/saw.py",
    "sheds/saw.toml",
    "sheds/{row}.md",
];

fn planted(store: &mut MemoryObjects, paths: &[&str]) -> Oid {
    let mut here: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for path in paths {
        match path.split_once('/') {
            Some((folder, inside)) => here.entry(folder).or_default().push(inside),
            None => {
                here.entry(path).or_default();
            }
        }
    }
    let mut entries = Vec::new();
    for (name, inside) in here {
        let (mode, id) = match inside.is_empty() {
            true => (Mode::Regular, blob(store, b"pears\n")),
            false => (Mode::Directory, planted(store, &inside)),
        };
        let name = name.as_bytes().to_vec();
        entries.push(TreeEntry { mode, name, id });
    }
    let tree = Tree { entries }.serialize();
    store.put(Kind::Tree, &tree).unwrap()
}

fn orchard(bounds: Bounds, paths: &[&str]) -> MemorySandbox {
    let sandbox = MemorySandbox::default();
    sandbox.chain.init(forge::PROGRAM, &bounds).unwrap();
    create(&sandbox, REPO, HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let tree = planted(&mut store, paths);
    let head = commit(&mut store, tree, &[], TIME as i64, "Plant");
    let pack = pack_of(&store, &all_ids(&store));
    let moved = [(Hash::Sha1.zero(), head, "refs/heads/main")];
    push(&sandbox, OWNER, REPO, &moved, &pack).unwrap();
    sandbox
}

fn searched(
    sandbox: &MemorySandbox,
    glob: &str,
    exclude: Option<&str>,
    cursor: Option<&str>,
) -> Result<Value, program::Error> {
    let asked = ToolQuery::Grep(GrepArgs {
        repo: REPO.into(),
        rev: None,
        pattern: Some("pears".into()),
        patterns: None,
        ignore_case: None,
        prefix: None,
        glob: Some(glob.into()),
        exclude: exclude.map(str::to_owned),
        mode: None,
        limit: None,
        cursor: cursor.map(str::to_owned),
    });
    let replied = ask(sandbox, &Query::Tool(asked))?;
    let Reply::Tool { json, .. } = abi::decode(&replied).unwrap() else {
        panic!("a tool query answers Tool");
    };
    Ok(serde_json::from_str(&json).unwrap())
}

fn last_page(sandbox: &MemorySandbox, glob: &str) -> (usize, Result<Value, program::Error>) {
    let mut pages = 1;
    let mut cursor: Option<String> = None;
    loop {
        let answered = searched(sandbox, glob, None, cursor.as_deref());
        let next = answered
            .as_ref()
            .ok()
            .and_then(|page| page["next"].as_str());
        cursor = next.map(str::to_owned);
        if cursor.is_none() {
            return (pages, answered);
        }
        pages += 1;
    }
}

#[test]
fn a_brace_group_in_a_glob_is_any_one_of_its_alternatives() {
    let sandbox = orchard(bounds(), &ORCHARD);
    let cases = [
        (
            "*.{py,sh}",
            None,
            json!(["pick.sh", "press.py", "sheds/saw.py"]),
        ),
        (
            "{sheds/*.toml,press.*}",
            None,
            json!(["press.py", "sheds/saw.toml"]),
        ),
        (
            "*.{p{y,l},toml}",
            None,
            json!(["press.py", "sheds/saw.py", "sheds/saw.toml"]),
        ),
        ("{row}.md", None, json!(["sheds/{row}.md"])),
        (
            "*",
            Some("*.{py,sh}"),
            json!(["sheds/saw.toml", "sheds/{row}.md"]),
        ),
    ];
    for (glob, exclude, files) in cases {
        let answered = searched(&sandbox, glob, exclude, None).unwrap();
        assert_eq!(answered["files"], files, "{glob}");
    }
}

#[test]
fn a_glob_that_names_no_file_is_refused() {
    let sandbox = orchard(bounds(), &ORCHARD);
    for (glob, exclude) in [("*.rs", None), ("*.{py", None), ("*.toml", Some("sheds"))] {
        let refused = searched(&sandbox, glob, exclude, None).unwrap_err();
        assert!(
            refused.message.contains("names no file"),
            "{glob}: {refused}"
        );
    }
}

#[test]
fn what_a_glob_names_is_counted_over_every_page_of_a_search() {
    let shelves: Vec<String> = (0..20).map(|n| format!("shelf{n:02}/jar.txt")).collect();
    let mut paths = vec!["aisle/first.py"];
    paths.extend(shelves.iter().map(String::as_str));
    let narrow = Bounds {
        tree_walk: 8,
        ..bounds()
    };
    let sandbox = orchard(narrow, &paths);

    let (pages, last) = last_page(&sandbox, "*.py");
    assert!(pages > 1, "{pages}");
    last.unwrap();

    let (pages, last) = last_page(&sandbox, "*.rs");
    assert!(pages > 1, "{pages}");
    assert!(last.unwrap_err().message.contains("names no file"));
}
