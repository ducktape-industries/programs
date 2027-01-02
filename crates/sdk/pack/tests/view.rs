//! A packed code says whom its view asks, apart from whom its program calls.
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use borsh::BorshSchema;
use borsh::schema::{BorshSchemaContainer, Definition};
use pack::{Routes, section};
use parts::{CALLS, SCHEMA};
use program::asks::{self, Asked};
use program::schema::{Callee, Calls, part, roots, taken_by_trait};
use wasm_encoder::{CustomSection, Module};

use crate::parts::{built, pack};

const ASKS_THE_TOWER: &str = "query bells/tower - Rung";
const RIDING: [&str; 2] = ["--view", "bell_view.wasm"];
const BUILT: [&str; 3] = [".", "bell", "packed.wasm"];
const OF_THE_BELLS: [&str; 2] = ["--interfaces", "bells=interfaces"];

/// The build of a bell whose view's code holds the mark of each of these asks, and beside it the interfaces
/// of the programs of its namespace.
fn asking(folder: &Path, asks: &[&str]) {
    built(folder);
    let marks = asks.iter().map(|ask| format!("71c04ef8a92d5b36{ask}\n"));
    let mut view = Module::new();
    view.section(&CustomSection {
        name: "data".into(),
        data: marks.collect::<String>().into_bytes().into(),
    });
    fs::write(folder.join("bell_view.wasm"), view.finish()).unwrap();
    for name in ["bell", "tower"] {
        interface_of(folder, &format!("interfaces/{name}"));
    }
}

fn interface_of(folder: &Path, program: &str) {
    let kept = folder.join(format!("{program}.schema"));
    fs::create_dir_all(kept.parent().unwrap()).unwrap();
    fs::copy(folder.join(format!("bell.{}", SCHEMA.name)), kept).unwrap();
}

fn asked(folder: &Path, args: &[&[&str]]) -> (Vec<u8>, Vec<Callee>) {
    let packed = pack(folder, &args.concat());
    assert!(packed.status.success(), "{packed:?}");
    let code = fs::read(folder.join("packed.wasm")).unwrap();
    let asks = section(&code, asks::SECTION).unwrap().unwrap();
    let asks: Calls = abi::decode(&asks).unwrap();
    (code, asks.into_iter().map(|(callee, _)| callee).collect())
}

fn program(id: &str) -> Callee {
    Callee::Program(id.to_owned())
}

#[test]
fn a_packed_program_says_whom_its_view_asks_beside_whom_it_calls_itself() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let of_its_own_program = "query bells/bell bells *";
    let of_one_it_calls = "op acme/clock clocks *";
    asking(
        folder,
        &[ASKS_THE_TOWER, of_its_own_program, of_one_it_calls],
    );
    let whole = fs::read(folder.join("interfaces/tower.schema")).unwrap();
    let calls: Calls = vec![(Callee::Role("clocks".into()), whole)];
    let calls = abi::encode(&calls);
    fs::write(folder.join(format!("bell.{}", CALLS.name)), &calls).unwrap();

    let (code, asks) = asked(folder, &[&RIDING, &OF_THE_BELLS, &BUILT]);
    assert_eq!(asks, [program("bells/tower")]);
    let own = section(&code, CALLS.section).unwrap().unwrap();
    assert_eq!(
        own, calls,
        "what the program calls is as its crate wrote it"
    );
}

#[test]
fn a_view_says_what_it_asks_of_a_program_that_its_own_calls_by_a_trait_alone() {
    #[allow(dead_code)]
    #[derive(BorshSchema)]
    #[borsh(use_discriminant = true)]
    enum Takes {
        ByTrait = 0xff,
    }

    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    asking(folder, &[ASKS_THE_TOWER]);
    let by_trait = abi::section::schema::interface::<Takes, (), ()>("tower", &[], &[]);
    let calls: Calls = vec![(program("bells/tower"), borsh::to_vec(&by_trait).unwrap())];
    let calls = abi::encode(&calls);
    fs::write(folder.join(format!("bell.{}", CALLS.name)), calls).unwrap();
    let (_, asks) = asked(folder, &[&RIDING, &OF_THE_BELLS, &BUILT]);
    assert_eq!(asks, [program("bells/tower")]);
}

#[test]
fn a_view_says_each_op_and_query_it_asks_of_a_role_by_its_trait() {
    let by_trait = [
        "trait-query files files Stat Stood",
        "trait-op files files Commit",
    ];
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    asking(folder, &by_trait);
    let (code, asks) = asked(folder, &[&RIDING, &BUILT]);
    let files = Callee::Role("files".to_owned());
    assert_eq!(asks, [files]);
    let said = section(&code, asks::SECTION).unwrap().unwrap();
    let said: Calls = abi::decode(&said).unwrap();
    let said: BorshSchemaContainer = borsh::from_slice(&said[0].1).unwrap();
    let mut said = taken_by_trait(&said);
    said.sort();
    assert_eq!(said, ["files", "files/op/Commit", "files/query/Stat"]);

    let implements = program::schema::asking("bell", &["files"]);
    fs::write(folder.join(format!("bell.{}", SCHEMA.name)), implements).unwrap();
    let (_, asks) = asked(folder, &[&RIDING, &BUILT]);
    assert_eq!(asks, [], "its own program implements the trait");
}

#[test]
fn a_view_asks_a_role_by_the_record_of_the_roles_own_crate_unless_its_program_fills_it() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let of_a_role_its_program_fills = "query bells-role bells Rung";
    asking(
        folder,
        &[
            "query council-role council Rung",
            of_a_role_its_program_fills,
        ],
    );
    interface_of(folder, "roles/council-role");
    let of_the_roles = ["--interfaces", "=roles"];
    let (_, asks) = asked(folder, &[&RIDING, &of_the_roles, &BUILT]);
    assert_eq!(asks, [Callee::Role("council".to_owned())]);
}

#[test]
fn a_program_of_the_same_name_in_another_namespace_is_another_program() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    asking(folder, &["query acme/bell - Rung"]);
    let refused = pack(folder, &[&RIDING[..], &OF_THE_BELLS, &BUILT].concat());
    assert!(!refused.status.success(), "{refused:?}");
    interface_of(folder, "acmes/bell");
    let its_own = ["--interfaces", "acme=acmes"];
    let (_, asks) = asked(folder, &[&RIDING, &OF_THE_BELLS, &its_own, &BUILT]);
    assert_eq!(asks, [program("acme/bell")]);
}

#[test]
fn a_view_with_no_program_behind_it_says_whom_it_asks() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    asking(folder, &[ASKS_THE_TOWER, "query clock - Rung"]);
    interface_of(folder, "system/clock");
    let of_no_namespace = ["--interfaces", "=system"];
    let view = ["bell_view.wasm", "packed.wasm"];
    let (_, asks) = asked(
        folder,
        &[&["--alone"], &OF_THE_BELLS, &of_no_namespace, &view],
    );
    assert_eq!(asks, [program("bells/tower"), program("clock")]);
}

#[test]
fn a_view_that_asks_a_program_whose_interface_nobody_gave_is_not_packed() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    asking(folder, &[ASKS_THE_TOWER]);
    let refused = pack(folder, &[&RIDING[..], &BUILT].concat());
    assert!(!refused.status.success());
    let said = String::from_utf8(refused.stderr).unwrap();
    for named in ["bells/tower", "tower.schema", "--interfaces bells="] {
        assert!(said.contains(named), "{said}");
    }
}

#[test]
fn an_interface_that_does_not_read_is_named_as_the_view_that_asks_it_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    asking(folder, &[ASKS_THE_TOWER]);
    fs::write(folder.join("interfaces/tower.schema"), []).unwrap();
    let refused = pack(folder, &[&RIDING[..], &OF_THE_BELLS, &BUILT].concat());
    assert!(!refused.status.success());
    let said = String::from_utf8(refused.stderr).unwrap();
    assert!(said.contains("interfaces/tower.schema"), "{said}");
}

fn names(whole: &BorshSchemaContainer, of: &str) -> Vec<String> {
    match whole.get_definition(of) {
        Some(Definition::Enum { variants, .. }) => {
            variants.iter().map(|(_, name, _)| name.clone()).collect()
        }
        _ => Vec::new(),
    }
}

#[test]
fn a_program_meets_whatever_part_of_its_own_interface_is_asked_of_it() {
    let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../founding/interfaces");
    for record in fs::read_dir(kept).unwrap() {
        let record = record.unwrap().path();
        let whole = pack::interface(&fs::read(&record).unwrap()).unwrap().schema;
        let of = roots(&whole).unwrap();
        let queries = names(&whole, of.query);
        // Each alone, so that no other brings a type it lacks.
        let alone = queries
            .iter()
            .map(|query| Routes::from([(query.clone(), BTreeSet::new())]));
        let answered = names(&whole, of.reply)
            .into_iter()
            .zip(queries.iter().cycle());
        let answered =
            answered.map(|(reply, query)| Routes::from([(query.clone(), BTreeSet::from([reply]))]));
        let ops = (None, Routes::new());
        let queries = alone
            .chain(answered)
            .map(|routes| (Some(BTreeSet::new()), routes));
        for (ops, routes) in queries.chain([ops]) {
            let asked = Asked {
                program: record.display().to_string(),
                callee: program("asked"),
                ops,
                queries: Some(routes.clone()),
            };
            let part = part::asked(&whole, &asked).unwrap();
            let met = pack::met(&part, &whole, &routes).unwrap();
            assert!(met.is_empty(), "{asked:?}: {met:?}");
        }
    }
}
