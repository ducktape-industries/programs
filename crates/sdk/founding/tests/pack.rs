//! What a program of this repository carries once packed: the guide in its folder, each protocol
//! version its record hashes to, each program its crate calls and what it cannot run without.
use std::fs;
use std::path::Path;

use abi::began::FIRST;
use borsh_json::parts::{CALLS, DELIVERED, GUIDE, PROTOCOLS, RECORDS, REQUIRES};
use program::crosspond::{Records, Spoken, records_in};
use program::requires;
use program::schema::{Callee, Calls};
use program::since;
use wasm_encoder::{CustomSection, Module};

fn module() -> Vec<u8> {
    let mut module = Module::new();
    module.section(&CustomSection {
        name: "mark".into(),
        data: since::marked(FIRST).to_vec().into(),
    });
    module.finish()
}

fn chat(dir: &Path) -> Vec<u8> {
    for name in ["chat", "chat_view", "chat.describe"] {
        fs::write(dir.join(format!("{name}.wasm")), module()).unwrap();
    }
    founding::write_schemas(dir, &["chat"]).unwrap();
    let source = pack::Source {
        repo: founding::REPO.to_owned(),
        commit: "0".repeat(40),
    };
    founding::pack(dir, "chat", None, &source).unwrap()
}

fn section(code: &[u8], name: &str) -> Vec<u8> {
    pack::section(code, name).unwrap().unwrap()
}

#[test]
fn a_packed_program_names_each_version_it_speaks_by_the_record_it_carries() {
    let dir = tempfile::tempdir().unwrap();
    let packed = chat(dir.path());
    let spoken: Spoken = abi::decode(&section(&packed, PROTOCOLS.section)).unwrap();
    let records: Records = abi::decode(&section(&packed, RECORDS.section)).unwrap();
    assert!(!spoken.is_empty());
    for (role, versions) in spoken {
        let recorded: Vec<[u8; 32]> = records_in(records.clone(), &role)
            .iter()
            .map(|record| protocol::version_of(record))
            .collect();
        assert_eq!(recorded, versions, "{role}");
    }
}

#[test]
fn a_packed_program_names_each_program_its_crate_calls() {
    let dir = tempfile::tempdir().unwrap();
    let packed = chat(dir.path());
    let calls: Calls = abi::decode(&section(&packed, CALLS.section)).unwrap();
    let called: Vec<Callee> = calls.into_iter().map(|(callee, _)| callee).collect();
    let role = |role: &str| Callee::Role(role.into());
    for callee in [
        role("programs"),
        role("identity"),
        role("hierarchy"),
        Callee::Program("ducktape-industries/conversations".into()),
    ] {
        assert!(called.contains(&callee), "{called:?}");
    }
    assert!(!called.contains(&Callee::Program(chat::PROGRAM.into())));
    assert!(!called.contains(&role("chat")), "{called:?}");
}

#[test]
fn a_packed_program_records_the_shape_of_a_delivery_it_is_an_end_of() {
    let dir = tempfile::tempdir().unwrap();
    let taken = pack::delivered(&chat(dir.path())).unwrap().unwrap();
    founding::write_schemas(dir.path(), &["crosspond", "wake"]).unwrap();
    let recorded = |program: &str| {
        let written = dir.path().join(format!("{program}.{}", DELIVERED.name));
        pack::delivered(&fs::read(written).unwrap()).unwrap()
    };
    let handed = recorded("crosspond").unwrap();
    assert!(pack::deliveries(&handed, &taken).is_empty());
    assert_eq!(recorded("wake"), None);
}

#[test]
fn a_packed_program_states_what_it_cannot_run_without() {
    let dir = tempfile::tempdir().unwrap();
    let packed = chat(dir.path());
    let stated = requires::read(&section(&packed, REQUIRES.section)).unwrap();
    assert_eq!(stated, requires::of::<chat::Chat>());
    assert!(!stated.programs.is_empty());
}

#[test]
fn a_packed_program_carries_its_readme_as_its_guide() {
    let dir = tempfile::tempdir().unwrap();
    let packed = chat(dir.path());
    let readme = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/chat/README.md");
    assert_eq!(section(&packed, GUIDE.section), fs::read(readme).unwrap());
}
