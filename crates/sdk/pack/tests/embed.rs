use wasm_encoder::{CustomSection, Module};
use wasmparser::{Parser, Payload};

fn section(bytes: &[u8], name: &str) -> Vec<Vec<u8>> {
    Parser::new(0)
        .parse_all(bytes)
        .filter_map(|payload| match payload.unwrap() {
            Payload::CustomSection(section) if section.name() == name => {
                Some(section.data().to_vec())
            }
            _ => None,
        })
        .collect()
}

fn module(tag: &str) -> Vec<u8> {
    let mut module = Module::new();
    module.section(&CustomSection {
        name: "tag".into(),
        data: tag.as_bytes().into(),
    });
    module.finish()
}

#[test]
fn embedding_replaces_and_stripping_restores_the_program() {
    let program = module("program");
    let view = Module::new().finish();
    let packed = pack::embed_view(&program, &view).unwrap();
    assert_eq!(
        section(&packed, pack::VIEW_SECTION),
        std::slice::from_ref(&view)
    );
    assert_eq!(pack::embed_view(&packed, &view).unwrap(), packed);
    assert_eq!(
        pack::strip_section(&packed, pack::VIEW_SECTION).unwrap(),
        program
    );
    let replaced = pack::embed_view(&packed, &program).unwrap();
    assert_eq!(
        section(&replaced, pack::VIEW_SECTION),
        std::slice::from_ref(&program)
    );
    let mut duplicate = packed.clone();
    duplicate.extend_from_slice(&packed[program.len()..]);
    assert_eq!(pack::embed_view(&duplicate, &view).unwrap(), packed);
    assert!(pack::embed_view(b"broken", &view).is_err());
    assert!(pack::embed_view(&program, b"broken").is_err());
    assert!(pack::embed_view(&program, b"\0asm\x0d\0\x01\0").is_err());
}

#[test]
fn a_views_manifests_and_words_ride_beside_it_and_go_with_it() {
    use program::view::{
        ANSWERS_MANIFEST_SECTION, MANIFEST_SECTION, NOTIFIER_MANIFEST_SECTION, WORDS_SECTION,
    };
    let program = module("program");
    let view = |manifests: &[(&str, &str)]| {
        let mut view = Module::new();
        for (name, text) in manifests {
            view.section(&CustomSection {
                name: (*name).into(),
                data: text.as_bytes().into(),
            });
        }
        view.finish()
    };
    let notifying = view(&[
        (MANIFEST_SECTION, "face"),
        (NOTIFIER_MANIFEST_SECTION, "notices"),
        (ANSWERS_MANIFEST_SECTION, "answers"),
        (WORDS_SECTION, "words"),
    ]);
    let packed = pack::embed_view(&program, &notifying).unwrap();
    assert_eq!(section(&packed, MANIFEST_SECTION), [b"face"]);
    assert_eq!(section(&packed, NOTIFIER_MANIFEST_SECTION), [b"notices"]);
    assert_eq!(section(&packed, ANSWERS_MANIFEST_SECTION), [b"answers"]);
    assert_eq!(section(&packed, WORDS_SECTION), [b"words"]);
    assert_eq!(pack::embed_view(&packed, &notifying).unwrap(), packed);
    let quiet = view(&[(MANIFEST_SECTION, "later face")]);
    let packed = pack::embed_view(&packed, &quiet).unwrap();
    assert_eq!(section(&packed, pack::VIEW_SECTION), [quiet]);
    assert_eq!(section(&packed, MANIFEST_SECTION), [b"later face"]);
    assert!(section(&packed, NOTIFIER_MANIFEST_SECTION).is_empty());
    assert!(section(&packed, ANSWERS_MANIFEST_SECTION).is_empty());
    assert!(section(&packed, WORDS_SECTION).is_empty());
}

#[test]
fn a_describe_module_rides_beside_the_view_and_imports_nothing() {
    let program = Module::new().finish();
    let view = module("view");
    let describe = module("describe");
    let packed = pack::embed_view(&program, &view).unwrap();
    let both = pack::embed_describe(&packed, &describe).unwrap();
    assert_eq!(section(&both, pack::VIEW_SECTION), [view]);
    assert_eq!(
        section(&both, pack::DESCRIBE_SECTION),
        std::slice::from_ref(&describe)
    );
    assert_eq!(pack::embed_describe(&both, &describe).unwrap(), both);
    assert_eq!(
        pack::strip_section(&both, pack::DESCRIBE_SECTION).unwrap(),
        packed
    );
    let mut importing = Module::new();
    let mut types = wasm_encoder::TypeSection::new();
    types.ty().function([], []);
    importing.section(&types);
    let mut imports = wasm_encoder::ImportSection::new();
    imports.import("env", "f", wasm_encoder::EntityType::Function(0));
    importing.section(&imports);
    let importing = importing.finish();
    assert!(pack::embed_describe(&program, &importing).is_err());
    assert!(pack::embed_warning(&program, &importing).is_err());
    let warning = module("warning");
    let warned = pack::embed_warning(&both, &warning).unwrap();
    assert_eq!(section(&warned, pack::WARNING_SECTION), [warning]);
    assert_eq!(section(&warned, pack::DESCRIBE_SECTION), [describe]);
}

#[test]
fn a_view_with_no_program_behind_it_is_stamped_with_the_commit_it_was_built_from() {
    let folder = tempfile::tempdir().unwrap();
    let (view, out) = (
        folder.path().join("view.wasm"),
        folder.path().join("out.wasm"),
    );
    std::fs::write(&view, b"\0asm\x01\0\0\0").unwrap();
    let commit = "a".repeat(40);
    let pack = |flags: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_pack"))
            .args(flags)
            .args([&view, &out])
            .output()
            .unwrap()
    };
    let stamped = pack(&["--alone", "--commit", &commit, "--repo", "programs-lab"]);
    assert!(stamped.status.success(), "{stamped:?}");
    let source = pack::section(&std::fs::read(&out).unwrap(), pack::SOURCE_SECTION).unwrap();
    let named = pack::Source {
        repo: "programs-lab".into(),
        commit,
    };
    assert_eq!(source, Some(abi::encode(&named)));
    assert!(!pack(&["--alone", "--warns"]).status.success());
}
