use std::path::Path;

use borsh::schema::{BorshSchemaContainer, Definition};
use program::schema::{Roots, returned, roots};

const RETIRED_TABLES: Retired = Retired {
    lines: include_str!("../retired-tables.txt"),
    between: " ",
};
const RETIRED_WALKS: Retired = Retired {
    lines: include_str!("../retired-walks.txt"),
    between: ": ",
};
const WALKS: &str = include_str!("../../moves/walks.txt");
const BREAKING: &str = "breaking";

fn programs() -> impl Iterator<Item = &'static str> {
    founding::PROGRAMS
        .iter()
        .map(|(program, _)| *program)
        .chain(founding::UNVIEWED.iter().copied())
}

/// What `interfaces/` holds for a program, or for the crate of a role.
fn recorded(name: &str) -> BorshSchemaContainer {
    let recorded = founding::role(name).or_else(|| founding::schema(name));
    recorded.unwrap_or_else(|| panic!("{name} has no schema"))
}

fn tables(schema: &BorshSchemaContainer) -> Vec<String> {
    let declared = roots(schema).and_then(|roots| returned(schema, roots.tables?));
    (declared.unwrap_or_default().into_iter())
        .map(|(table, _)| table.to_owned())
        .collect()
}

fn walks(schema: &BorshSchemaContainer) -> Vec<String> {
    program::schema::walks(schema).unwrap_or_default()
}

/// Lines that say what became of what a program no longer declares, each its program, its name and why.
struct Retired {
    lines: &'static str,
    between: &'static str,
}

impl Retired {
    fn what_became(&self, program: &str, name: &str) -> Option<&'static str> {
        let begins = [program, name, ""].join(self.between);
        let mut said = self.lines.lines();
        said.find_map(|line| line.strip_prefix(&begins))
            .map(str::trim)
    }

    fn unexplained(&self, program: &str, was: &[String], is: &[String]) -> Vec<String> {
        let explained =
            |name: &str| (self.what_became(program, name)).is_some_and(|why| !why.is_empty());
        (was.iter())
            .filter(|name| !is.contains(name) && !explained(name))
            .map(|name| [program, name.as_str()].join(self.between))
            .collect()
    }

    fn retaken(&self, program: &str, is: &[String]) -> Vec<String> {
        (is.iter())
            .filter(|name| self.what_became(program, name).is_some())
            .map(|name| [program, name.as_str()].join(self.between))
            .collect()
    }
}

#[test]
fn no_table_takes_a_prefix_a_retired_one_left() {
    let is = ["usage/".to_owned(), "o/".to_owned()];
    let retired = Retired {
        lines: "harness usage/ cleared by a walk",
        ..RETIRED_TABLES
    };
    assert_eq!(retired.retaken("harness", &is), ["harness usage/"]);
    assert!(retired.retaken("chat", &is).is_empty());
    for program in programs().chain(founding::UNFOUNDED.iter().copied()) {
        let is = tables(&founding::schema(program).unwrap());
        let taken = RETIRED_TABLES.retaken(program, &is);
        assert!(
            taken.is_empty(),
            "a network may hold a retired table's rows under these prefixes: {taken:?}"
        );
    }
}

#[test]
fn a_table_goes_only_with_what_became_of_its_rows() {
    let was = ["l/".to_owned(), "o/".to_owned()];
    let is = ["o/".to_owned()];
    let left = |lines: &'static str| {
        let retired = Retired {
            lines,
            ..RETIRED_TABLES
        };
        retired.unexplained("hierarchy", &was, &is)
    };
    assert_eq!(left("# hierarchy l/ in a comment"), ["hierarchy l/"]);
    assert_eq!(left("hierarchy l/"), ["hierarchy l/"], "a reason is said");
    assert_eq!(left("chat l/ moved by a walk"), ["hierarchy l/"]);
    assert!(left("hierarchy l/ moved by a walk").is_empty());
}

#[test]
fn no_walk_takes_the_name_of_a_retired_one() {
    for program in programs().chain(founding::UNFOUNDED.iter().copied()) {
        let is = walks(&founding::schema(program).unwrap());
        let taken = RETIRED_WALKS.retaken(program, &is);
        assert!(
            taken.is_empty(),
            "a network that ran the walk these names had passes over the one that has them now: {taken:?}"
        );
    }
}

#[test]
fn a_walk_goes_only_with_why_no_network_loses_rows_by_it() {
    let was = [
        "asks listed".to_owned(),
        "asks listed, newest first".to_owned(),
    ];
    let is = [was[1].clone()];
    let left = |lines: &'static str| {
        let retired = Retired {
            lines,
            ..RETIRED_WALKS
        };
        retired.unexplained("secrets", &was, &is)
    };
    assert!(left("secrets: asks listed: another walk moves them").is_empty());
    for says_nothing_of_it in [
        "",
        "secrets: asks listed:",
        "secrets: asks listed, newest first: another walk moves them",
        "valset: asks listed: another walk moves them",
    ] {
        assert_eq!(left(says_nothing_of_it), ["secrets: asks listed"]);
    }
}

#[test]
fn every_program_names_the_walks_its_upgrades_make() {
    let mut listed = Vec::new();
    for program in programs().chain(founding::UNFOUNDED.iter().copied()) {
        let named = walks(&founding::schema(program).unwrap()).into_iter();
        listed.extend(named.map(|walk| format!("{program}: {walk}")));
    }
    let mut lines: Vec<&str> = WALKS
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    listed.sort();
    lines.sort();
    assert_eq!(listed, lines, "Program::WALKS is moves::names of MOVES");
}

#[test]
fn the_committed_interfaces_are_the_built_ones() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("interfaces");
    let write = std::env::var_os("INTERFACES_WRITE");
    let every: Vec<&str> = programs()
        .chain(founding::UNFOUNDED.iter().copied())
        .chain(founding::ROLES.iter().copied())
        .collect();
    let mut stale = Vec::new();
    if let Some(asked) = &write {
        let mut lost = Vec::new();
        let mut walked_no_more = Vec::new();
        let mut otherwise = Vec::new();
        for program in &every {
            let Ok(kept) = std::fs::read(dir.join(format!("{program}.schema"))) else {
                continue;
            };
            let was = pack::interface(&kept).unwrap().schema;
            let is = recorded(program);
            lost.extend(RETIRED_TABLES.unexplained(program, &tables(&was), &tables(&is)));
            walked_no_more.extend(RETIRED_WALKS.unexplained(program, &walks(&was), &walks(&is)));
            let found = pack::differences(&was, &is).unwrap();
            let refused = (found.iter()).filter(|difference| difference.change.is_refused());
            otherwise.extend(refused.map(|difference| format!("{program} {difference}")));
        }
        assert!(
            lost.is_empty(),
            "these tables are declared no longer, and a network that passed over versions may hold \
             their rows: {lost:?}. Say in crates/sdk/founding/retired-tables.txt what becomes of them"
        );
        assert!(
            walked_no_more.is_empty(),
            "no upgrade makes these walks any more, and a network that passed over versions, or is in the \
             middle of one, may hold rows it has yet to move: {walked_no_more:?}. Say in \
             crates/sdk/founding/retired-walks.txt why no network loses rows by it"
        );
        assert!(
            otherwise.is_empty() || *asked == BREAKING,
            "a shape that a network or a reader keeps is read otherwise, or an op or a query is gone: \
             {otherwise:#?}. Keep the shape and append beside it, and keep the name, deprecated. Where it has \
             to go, its Set passes the schema check if no network runs it, or once a ruling in the tools \
             repo's rulings/ covers it: write it with INTERFACES_WRITE={BREAKING}"
        );
        for waived in &otherwise {
            eprintln!(
                "INTERFACES_WRITE={BREAKING} lets this by, and its Set needs a ruling: {waived}"
            );
        }
    }
    for program in &every {
        let built = protocol::baseline(&recorded(program)).unwrap();
        let path = dir.join(format!("{program}.schema"));
        if write.is_some() {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &built).unwrap();
        } else if std::fs::read(&path).ok() != Some(built) {
            stale.push(*program);
        }
    }
    let committed: Vec<String> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    let unknown: Vec<&String> = committed
        .iter()
        .filter(|name| {
            !every
                .iter()
                .any(|program| **name == format!("{program}.schema"))
        })
        .collect();
    assert!(
        stale.is_empty() && unknown.is_empty(),
        "interfaces/ is not what the programs and roles build (stale: {stale:?}, neither: {unknown:?}): \
         write it again with INTERFACES_WRITE=1"
    );
}

#[test]
fn every_founded_program_has_a_valid_schema_of_its_op_query_and_reply() {
    for program in programs() {
        let schema = founding::schema(program).unwrap_or_else(|| panic!("{program} has no schema"));
        schema
            .validate()
            .unwrap_or_else(|error| panic!("{program}: {error:?}"));
        let Some(Roots {
            op,
            query,
            reply,
            returns: Some(returns),
            ..
        }) = roots(&schema)
        else {
            panic!("{program}: the root names no op, query, reply and returns");
        };
        let rooted = [op, query, reply, returns]
            .iter()
            .all(|declaration| schema.get_definition(*declaration).is_some());
        assert!(rooted, "{program}");
    }
}

#[test]
fn every_baseline_reads_back_as_the_interface_its_program_builds() {
    for program in programs() {
        let schema = founding::schema(program).unwrap();
        let baseline = protocol::baseline(&schema).unwrap();
        assert!(std::str::from_utf8(&baseline).is_ok(), "{program}");
        assert_eq!(
            pack::interface(&baseline).unwrap().schema,
            schema,
            "{program}"
        );
        let packed = borsh::to_vec(&schema).unwrap();
        assert_eq!(
            pack::interface(&packed).unwrap().schema,
            schema,
            "{program}"
        );
    }
}

#[test]
fn a_name_no_program_carries_has_no_schema() {
    assert!(founding::schema("nowhere").is_none());
}

#[test]
fn a_program_with_no_schema_is_refused_by_name() {
    let release = tempfile::tempdir().unwrap();
    assert!(founding::write_schemas(release.path(), &["chat"]).is_ok());
    assert!(release.path().join("chat.schema").exists());
    assert!(release.path().join("chat.tools").exists());
    assert!(founding::write_schemas(release.path(), &["nowhere"]).is_err());
}

fn variants(schema: &BorshSchemaContainer, of: &str) -> Vec<String> {
    match schema.get_definition(of) {
        Some(Definition::Enum { variants, .. }) => {
            variants.iter().map(|(_, name, _)| name.clone()).collect()
        }
        _ => Vec::new(),
    }
}

#[test]
fn every_program_says_which_of_its_replies_answer_each_query() {
    for program in programs().chain(founding::UNFOUNDED.iter().copied()) {
        let schema = founding::schema(program).unwrap();
        let Roots { query, reply, .. } = roots(&schema).unwrap();
        let mut queries = variants(&schema, query);
        queries.sort();
        let said = founding::answers(program).unwrap();
        assert!(said.keys().eq(&queries), "{program}: {:?}", said.keys());
        let replies = variants(&schema, reply);
        for reply in said.values().flatten() {
            assert!(replies.contains(reply), "{program} answers {reply}");
        }
    }
}
