use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::Command;

use wasm_encoder::{CustomSection, Module};

const COMMIT: &str = "4cd69803b2faa3996ce1ddadbbc9b1d6e7641133";

fn module(tag: &str) -> Vec<u8> {
    let mut module = Module::new();
    module.section(&CustomSection {
        name: "tag".into(),
        data: tag.as_bytes().into(),
    });
    module.finish()
}

fn built(dir: &Path) {
    for name in ["chat", "chat_view", "chat.describe"] {
        fs::write(dir.join(format!("{name}.wasm")), module(name)).unwrap();
    }
    founding::write_schemas(dir, &["chat"]).unwrap();
}

fn parts(dir: &Path) -> Vec<OsString> {
    let named = [
        ("--code", "chat.wasm"),
        ("--describe", "chat.describe.wasm"),
        ("--schema", "chat.schema"),
        ("--tools", "chat.tools"),
        ("--flushes", "chat.flushes"),
        ("--protocols", "chat.protocols"),
        ("--records", "chat.records"),
        ("--calls", "chat.calls"),
        ("--guide", "chat.guide"),
        ("--requires", "chat.requires"),
        ("--tool-files", "chat.tool-files"),
    ];
    named
        .into_iter()
        .flat_map(|(flag, file)| [flag.into(), dir.join(file).into_os_string()])
        .collect()
}

fn pack(args: &[OsString]) -> (bool, String) {
    let (packed, _, stderr) = pack_printing(args);
    (packed, stderr)
}

fn pack_printing(args: &[OsString]) -> (bool, String, String) {
    let ran = Command::new(env!("CARGO_BIN_EXE_pack"))
        .args(args)
        .output()
        .unwrap();
    (
        ran.status.success(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        String::from_utf8_lossy(&ran.stderr).into_owned(),
    )
}

#[test]
fn pack_writes_the_bytes_a_founding_packs_from_the_same_parts() {
    let dir = tempfile::tempdir().unwrap();
    built(dir.path());
    let out = dir.path().join("packed.wasm");
    let mut args = parts(dir.path());
    for (flag, value) in [
        ("--view", dir.path().join("chat_view.wasm").into_os_string()),
        ("--commit", COMMIT.into()),
        ("--repo", founding::REPO.into()),
    ] {
        args.push(flag.into());
        args.push(value);
    }
    args.push(out.clone().into_os_string());
    let (packed, stdout, stderr) = pack_printing(&args);
    assert!(packed, "{stderr}");
    let source = founding::Source {
        repo: founding::REPO.into(),
        commit: COMMIT.into(),
    };
    let founded = founding::pack(dir.path(), "chat", None, &source).unwrap();
    let written = fs::read(&out).unwrap();
    assert_eq!(written, founded);
    let guide = fs::read(dir.path().join("chat.guide")).unwrap();
    assert_eq!(
        founding::section(&written, founding::GUIDE_SECTION).unwrap(),
        Some(guide)
    );
    let requires = founding::section(&written, founding::REQUIRES_SECTION)
        .unwrap()
        .expect("chat's code states what it needs");
    assert_eq!(
        program::requires::read(&requires).unwrap(),
        program::requires::of::<chat::Chat>()
    );
    let spoken: program::crosspond::Spoken = abi::decode(
        &founding::section(&written, founding::PROTOCOLS_SECTION)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let records: program::crosspond::Records = abi::decode(
        &founding::section(&written, founding::RECORDS_SECTION)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert!(!spoken.is_empty());
    for (role, versions) in spoken {
        let recorded: Vec<[u8; 32]> = program::crosspond::records_in(records.clone(), &role)
            .iter()
            .map(|record| protocol::version_of(record))
            .collect();
        assert_eq!(
            recorded, versions,
            "{role}: each version is its record's sha256"
        );
    }
    let calls = founding::section(&written, founding::CALLS_SECTION)
        .unwrap()
        .expect("chat's code names the programs it calls");
    let calls: program::schema::Calls = abi::decode(&calls).unwrap();
    use program::schema::Callee;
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
    assert!(!called.contains(&Callee::Program("ducktape-industries/chat".into())));
    assert!(!called.contains(&role("chat")), "{called:?}");
    let put = blob::frame("program", &written).unwrap();
    let recorded = blob::contract::Entry::of(&put).unwrap();
    let id = abi::hex(recorded.id.digest());
    assert_eq!(stdout, format!("code id: {id} {}\n", out.display()));
}

#[test]
fn pack_embeds_the_warning_module_it_is_given_and_none_otherwise() {
    let dir = tempfile::tempdir().unwrap();
    built(dir.path());
    let out = dir.path().join("packed.wasm");
    let mut plain = parts(dir.path());
    let mut warned = plain.clone();
    let warning = dir.path().join("chat.warning.wasm");
    fs::write(&warning, module("chat.warning")).unwrap();
    warned.extend(["--warning".into(), warning.into_os_string()]);
    plain.push(out.clone().into_os_string());
    warned.push(out.clone().into_os_string());
    for (args, embedded) in [(plain, None), (warned, Some(module("chat.warning")))] {
        let (packed, stderr) = pack(&args);
        assert!(packed, "{stderr}");
        let written = fs::read(&out).unwrap();
        let section = founding::section(&written, founding::WARNING_SECTION).unwrap();
        assert_eq!(section, embedded);
    }
}

#[test]
fn a_program_crate_writes_the_schema_and_tools_a_founding_writes_for_it() {
    let dir = tempfile::tempdir().unwrap();
    founding::write_schemas(dir.path(), &["chat"]).unwrap();
    let (schema, tools) = borsh_json::tools::sections::<chat::Chat>().unwrap();
    assert_eq!(schema, fs::read(dir.path().join("chat.schema")).unwrap());
    assert_eq!(tools, fs::read(dir.path().join("chat.tools")).unwrap());
    let readme = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/chat/README.md");
    assert_eq!(
        fs::read(readme).unwrap(),
        fs::read(dir.path().join("chat.guide")).unwrap()
    );
}

#[test]
fn pack_refuses_a_missing_part_an_unknown_flag_and_a_commit_with_no_repo() {
    let dir = tempfile::tempdir().unwrap();
    built(dir.path());
    let out: OsString = dir.path().join("packed.wasm").into_os_string();
    let mut no_tools = parts(dir.path());
    no_tools.truncate(6);
    no_tools.push(out.clone());
    let mut unknown = parts(dir.path());
    unknown.extend(["--name".into(), "chat".into(), out.clone()]);
    let mut no_repo = parts(dir.path());
    no_repo.extend(["--commit".into(), COMMIT.into(), out]);
    for (args, said) in [
        (no_tools, "--tools is missing"),
        (unknown, "--name is not a flag of pack"),
        (no_repo, "--commit and --repo go together"),
    ] {
        let (packed, stderr) = pack(&args);
        assert!(!packed, "{said}");
        assert!(stderr.contains(said), "{said}: {stderr}");
    }
    assert!(!dir.path().join("packed.wasm").exists());
}
