use std::fs;
use std::path::Path;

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
    let packed = founding::embed(&program, &view).unwrap();
    assert_eq!(
        section(&packed, founding::VIEW_SECTION),
        std::slice::from_ref(&view)
    );
    assert_eq!(founding::embed(&packed, &view).unwrap(), packed);
    assert_eq!(
        founding::strip_section(&packed, founding::VIEW_SECTION).unwrap(),
        program
    );
    let replaced = founding::embed(&packed, &program).unwrap();
    assert_eq!(
        section(&replaced, founding::VIEW_SECTION),
        std::slice::from_ref(&program)
    );
    let mut duplicate = packed.clone();
    duplicate.extend_from_slice(&packed[program.len()..]);
    assert_eq!(founding::embed(&duplicate, &view).unwrap(), packed);
    assert!(founding::embed(b"broken", &view).is_err());
    assert!(founding::embed(&program, b"broken").is_err());
    assert!(founding::embed(&program, b"\0asm\x0d\0\x01\0").is_err());
}

#[test]
fn a_views_manifests_ride_beside_it_and_go_with_it() {
    use program::view::{MANIFEST_SECTION, NOTIFIER_MANIFEST_SECTION};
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
    ]);
    let packed = founding::embed(&program, &notifying).unwrap();
    assert_eq!(section(&packed, MANIFEST_SECTION), [b"face"]);
    assert_eq!(section(&packed, NOTIFIER_MANIFEST_SECTION), [b"notices"]);
    assert_eq!(founding::embed(&packed, &notifying).unwrap(), packed);
    let quiet = view(&[(MANIFEST_SECTION, "later face")]);
    let packed = founding::embed(&packed, &quiet).unwrap();
    assert_eq!(section(&packed, founding::VIEW_SECTION), [quiet]);
    assert_eq!(section(&packed, MANIFEST_SECTION), [b"later face"]);
    assert!(section(&packed, NOTIFIER_MANIFEST_SECTION).is_empty());
}

#[test]
fn a_describe_module_rides_beside_the_view_and_imports_nothing() {
    let program = Module::new().finish();
    let view = module("view");
    let describe = module("describe");
    let packed = founding::embed(&program, &view).unwrap();
    let both = founding::embed_describe(&packed, &describe).unwrap();
    assert_eq!(section(&both, founding::VIEW_SECTION), [view]);
    assert_eq!(
        section(&both, founding::DESCRIBE_SECTION),
        std::slice::from_ref(&describe)
    );
    assert_eq!(founding::embed_describe(&both, &describe).unwrap(), both);
    assert_eq!(
        founding::strip_section(&both, founding::DESCRIBE_SECTION).unwrap(),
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
    assert!(founding::embed_describe(&program, &importing).is_err());
    assert!(founding::embed_warning(&program, &importing).is_err());
    let warning = module("warning");
    let warned = founding::embed_warning(&both, &warning).unwrap();
    assert_eq!(section(&warned, founding::WARNING_SECTION), [warning]);
    assert_eq!(section(&warned, founding::DESCRIBE_SECTION), [describe]);
}

#[test]
fn a_schema_rides_beside_the_describe_module_and_names_an_op_a_query_and_a_reply() {
    let program = module("program");
    let chat = schema("chat");
    let packed = founding::embed_schema(&program, &chat).unwrap();
    assert_eq!(
        section(&packed, founding::SCHEMA_SECTION),
        std::slice::from_ref(&chat)
    );
    assert_eq!(founding::embed_schema(&packed, &chat).unwrap(), packed);
    assert!(founding::embed_schema(&program, b"\x05").is_err());
    let bare = borsh::to_vec(&borsh::schema::BorshSchemaContainer::for_type::<u64>()).unwrap();
    assert!(founding::embed_schema(&program, &bare).is_err());
}

fn release(dir: &Path) {
    for (program, view) in founding::PROGRAMS {
        fs::write(dir.join(format!("{program}.wasm")), module(program)).unwrap();
        fs::write(dir.join(format!("{view}.wasm")), module(view)).unwrap();
        let describe = format!("{program}.describe");
        fs::write(dir.join(format!("{describe}.wasm")), module(&describe)).unwrap();
    }
    for program in founding::UNVIEWED.iter().chain(founding::UNFOUNDED) {
        let stem = program.replace('-', "_");
        fs::write(dir.join(format!("{stem}.wasm")), module(program)).unwrap();
        let describe = format!("{stem}.describe");
        fs::write(dir.join(format!("{describe}.wasm")), module(&describe)).unwrap();
        if let Some(view) = founding::modules(program, None).unwrap() {
            fs::write(dir.join(format!("{view}.wasm")), module(view)).unwrap();
        }
    }
    for program in founding::WARNED {
        let warning = format!("{}.warning", program.replace('-', "_"));
        fs::write(dir.join(format!("{warning}.wasm")), module(&warning)).unwrap();
    }
    for view in founding::VIEWS {
        fs::write(dir.join(format!("{view}.wasm")), module(view)).unwrap();
    }
    let procedure = dir.join(format!("{}.wasm", founding::PROCEDURE));
    fs::write(procedure, module(founding::PROCEDURE)).unwrap();
    let programs = founding::PROGRAMS
        .iter()
        .map(|(program, _)| *program)
        .chain(founding::UNVIEWED.iter().copied())
        .chain(founding::UNFOUNDED.iter().copied());
    founding::write_schemas(dir, &programs.collect::<Vec<_>>()).unwrap();
}

fn schema(program: &str) -> Vec<u8> {
    borsh::to_vec(&founding::schema(program).unwrap()).unwrap()
}

#[test]
fn the_bundle_holds_founded_programs_and_optional_agent_assets() {
    let built = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    release(built.path());
    founding::bundle(built.path(), out.path(), &stamp(COMMIT), None, None).unwrap();

    let procedure = fs::read(out.path().join(abi::founding::FILE)).unwrap();
    assert_eq!(procedure, module(founding::PROCEDURE));
    for (program, view) in founding::PROGRAMS {
        let packed = fs::read(out.path().join(format!("{program}.wasm"))).unwrap();
        assert_eq!(section(&packed, "tag"), [program.as_bytes().to_vec()]);
        assert_eq!(section(&packed, founding::VIEW_SECTION), [module(view)]);
        let describe = module(&format!("{program}.describe"));
        assert_eq!(section(&packed, founding::DESCRIBE_SECTION), [describe]);
        assert_eq!(
            section(&packed, founding::SCHEMA_SECTION),
            [schema(program)]
        );
    }
    for program in founding::UNVIEWED {
        let packed = fs::read(out.path().join(format!("{program}.wasm"))).unwrap();
        assert_eq!(section(&packed, "tag"), [program.as_bytes().to_vec()]);
        assert!(section(&packed, founding::VIEW_SECTION).is_empty());
        let describe = module(&format!("{}.describe", program.replace('-', "_")));
        assert_eq!(section(&packed, founding::DESCRIBE_SECTION), [describe]);
        assert_eq!(
            section(&packed, founding::SCHEMA_SECTION),
            [schema(program)]
        );
    }
    let params = fs::read(out.path().join("forge.params")).unwrap();
    assert_eq!(
        abi::decode::<forge::Bounds>(&params).unwrap(),
        founding::forge_bounds()
    );
    let params = fs::read(out.path().join("files.params")).unwrap();
    let roots = files::paths::Roots::of(&params).unwrap();
    assert_eq!(roots, files::paths::Roots::new(founding::files_roots()));
    let hex: String = params.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(
        hex,
        "0300000004000000686f6d650101000600000073686172656400000400000063686174020101180000006475636b746170652d696e64757374726965732f63686174"
    );
    let home = ["home".to_owned(), "ada".to_owned()];
    assert!(roots.is_namespace_root(&home));
    let params = fs::read(out.path().join("halo.params")).unwrap();
    let lanes = abi::decode::<halo::Genesis>(&params).unwrap();
    assert_eq!(lanes.lanes, founding::halo_lanes().lanes);
    assert_eq!(lanes.grants, founding::halo_grants());
    let catalog = halo::Grants {
        grants: vec![halo::Capability::Submit],
        targets: vec![],
    };
    assert!(
        lanes
            .grants
            .contains(&(egress::PROGRAM.to_owned(), catalog))
    );
    let compute = halo::Grants {
        grants: vec![halo::Capability::Process, halo::Capability::Submit],
        targets: vec!["blobs".into()],
    };
    assert!(
        lanes
            .grants
            .contains(&("ducktape-industries/compute".to_owned(), compute))
    );
    let pinned: Vec<(&str, bool)> = lanes
        .lanes
        .iter()
        .map(|lane| (lane.name.as_str(), lane.pinned))
        .collect();
    assert_eq!(
        pinned,
        [
            ("ducktape/blobs", true),
            ("ducktape/live", false),
            ("ducktape/state", false),
            ("ducktape/halo", false),
            ("crosspond/relay", false),
            ("files/search", false),
            ("model/login", false),
            ("model/sign-in", false)
        ]
    );
    let params = fs::read(out.path().join("crosspond.params")).unwrap();
    let crosspond: crosspond::Founding = abi::decode(&params).unwrap();
    assert!(crosspond.links.is_empty());
    assert!(crosspond.offered.is_empty());

    let text = fs::read_to_string(out.path().join("founding.toml")).unwrap();
    let file: toml::Table = toml::from_str(&text).unwrap();
    let mut named: Vec<String> = ["programs", "views"]
        .iter()
        .flat_map(|list| file[*list].as_array().unwrap())
        .flat_map(|entry| ["code", "params"].map(|key| entry.get(key)))
        .flatten()
        .map(|path| path.as_str().unwrap().to_string())
        .collect();
    named.push("founding.toml".into());
    named.push(abi::founding::FILE.into());
    named.push("agent-ready.toml".into());
    named.push("default-agents".into());
    named.push(founding::onboarding::FOLDER.into());
    let founded: Vec<&str> = file["programs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|program| program["id"].as_str().unwrap())
        .collect();
    for hook in file["hooks"].as_array().unwrap() {
        let hook = hook.as_str().unwrap();
        assert!(founded.contains(&hook), "{hook} hooks but is not founded");
    }
    let text = fs::read_to_string(out.path().join("catalog.toml")).unwrap();
    let catalog: toml::Table = toml::from_str(&text).unwrap();
    let offered = catalog["programs"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|entry| ["code", "params"].map(|key| entry.get(key)))
        .flatten()
        .map(|path| path.as_str().unwrap().to_string());
    named.extend(offered);
    named.push("catalog.toml".into());
    named.sort();
    named.dedup();
    let mut held: Vec<String> = fs::read_dir(out.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    held.sort();
    assert_eq!(named, held);
}

#[test]
fn a_bundle_offers_the_networks_its_publisher_names() {
    let built = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    release(built.path());
    let anchors = built.path().join("anchors.toml");
    let example = format!(
        "[[offered]]\nnetwork = \"{}\"\nname = \"example\"\nepoch_length = 64\nepoch = 3\nports = [\"chat\"]\n",
        "0a1b2c3d".repeat(8)
    );
    fs::write(&anchors, example).unwrap();
    let source = stamp(COMMIT);
    founding::bundle(built.path(), out.path(), &source, None, Some(&anchors)).unwrap();
    let params = fs::read(out.path().join("crosspond.params")).unwrap();
    let crosspond: crosspond::Founding = abi::decode(&params).unwrap();
    let offered: Vec<&str> = crosspond
        .offered
        .iter()
        .map(|to| to.name.as_str())
        .collect();
    assert_eq!(offered, ["example"]);
}

#[test]
fn one_program_packs_to_the_bytes_the_bundle_holds_for_it() {
    let built = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    release(built.path());
    let source = stamp(COMMIT);
    founding::bundle(built.path(), out.path(), &source, None, None).unwrap();
    let offered: Vec<String> = founding::catalog::offers(founding::CATALOG)
        .unwrap()
        .iter()
        .filter(|offer| offer.packed.is_none())
        .map(founding::catalog::Offer::code)
        .collect();
    let viewed = founding::PROGRAMS.iter().map(|(program, _)| *program);
    let founded = viewed.chain(founding::UNVIEWED.iter().copied());
    for program in founded.chain(founding::VIEWS) {
        let bundled = fs::read(out.path().join(format!("{program}.wasm"))).unwrap();
        let packed = founding::pack(built.path(), program, None, &source).unwrap();
        assert_eq!(packed, bundled);
    }
    assert_eq!(founding::modules("chat", None).unwrap(), Some("chat_view"));
    assert_eq!(
        founding::modules("files", None).unwrap(),
        Some("files_view")
    );
    assert_eq!(
        founding::modules("pages", None).unwrap(),
        Some("pages_view")
    );
    assert_eq!(founding::modules("egress", None).unwrap(), None);
    assert_eq!(
        founding::modules("compute", None).unwrap(),
        Some("compute_view")
    );
    for program in founding::UNFOUNDED {
        let view = founding::modules(program, None).unwrap();
        let packed = founding::pack(built.path(), program, None, &source).unwrap();
        assert_eq!(section(&packed, "tag"), [program.as_bytes().to_vec()]);
        assert_eq!(
            section(&packed, founding::VIEW_SECTION),
            Vec::from_iter(view.map(module))
        );
        let file = format!("{program}.wasm");
        assert_eq!(out.path().join(&file).exists(), offered.contains(&file));
    }
    assert_eq!(
        founding::modules("explorer-view", None).unwrap(),
        Some("explorer_view")
    );
    assert!(founding::modules("explorer-view", Some("chat-view")).is_err());
    assert!(founding::modules("chat-view", None).is_err());
    assert_eq!(
        founding::modules("harness", None).unwrap(),
        Some("agents_work_view")
    );
    for (named, module) in [
        ("agents-log-view", "agents_log_view"),
        ("agents-activity-view", "agents_activity_view"),
    ] {
        let view = founding::modules("harness", Some(named)).unwrap();
        assert_eq!(view, Some(module));
    }
    let other = founding::modules("harness", Some("chat-view")).unwrap_err();
    assert_eq!(
        other.to_string(),
        "chat-view is not a view that rides harness"
    );
    assert!(founding::pack(built.path(), "chat-view", None, &source).is_err());
}

const COMMIT: &str = "4cd69803b2faa3996ce1ddadbbc9b1d6e7641133";

fn stamp(commit: &str) -> founding::Source {
    founding::Source {
        repo: founding::REPO.into(),
        commit: commit.into(),
    }
}

#[test]
fn every_program_and_view_a_pack_holds_names_the_commit_it_was_built_from() {
    let built = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    release(built.path());
    founding::bundle(built.path(), out.path(), &stamp(COMMIT), None, None).unwrap();
    let mut named = Vec::new();
    for entry in fs::read_dir(out.path()).unwrap() {
        let file = entry.unwrap().file_name().into_string().unwrap();
        let program_or_view = file.ends_with(".wasm") && file != abi::founding::FILE;
        if program_or_view {
            let code = fs::read(out.path().join(&file)).unwrap();
            let source = section(&code, founding::SOURCE_SECTION);
            assert_eq!(source, [abi::encode(&stamp(COMMIT))], "{file}");
            named.push(file);
        }
    }
    for held in ["chat.wasm", "explorer_view.wasm"] {
        assert!(named.iter().any(|file| file == held), "{named:?}");
    }
}

#[test]
fn a_network_founded_from_a_pack_says_the_commit_of_every_program() {
    use programs::{Entry, Provenance, Query, Reply, View};
    let built = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    release(built.path());
    founding::bundle(built.path(), out.path(), &stamp(COMMIT), None, None).unwrap();
    let text = fs::read_to_string(out.path().join("founding.toml")).unwrap();
    let file: toml::Table = toml::from_str(&text).unwrap();
    let mut chain = program::MockChain::default();
    chain.seat::<programs::Programs>(programs::PROGRAM);
    let listed = |list: &str, name: &str| -> Vec<(String, abi::BlobId)> {
        let entries = file[list].as_array().unwrap().iter();
        entries
            .map(|entry| {
                let code = fs::read(out.path().join(entry["code"].as_str().unwrap())).unwrap();
                let id = chain.put_blob(programs::CODE_KIND, code).unwrap();
                (entry[name].as_str().unwrap().to_owned(), id)
            })
            .collect()
    };
    let founded = listed("programs", "id");
    let views = listed("views", "name");
    let genesis = programs::Genesis {
        programs: founded
            .iter()
            .map(|(program, code)| Entry {
                program: program.clone(),
                code: *code,
                params: Vec::new(),
            })
            .collect(),
        views: views
            .into_iter()
            .map(|(name, view)| View { name, view })
            .collect(),
        hooks: Vec::new(),
        roles: program::Roles::default(),
        namespaces: Vec::new(),
    };
    chain.init(programs::PROGRAM, &genesis).unwrap();
    let asked = chain.query(programs::PROGRAM, &Query::Sources).unwrap();
    let Reply::Sources { programs: said, .. } = asked else {
        panic!("Sources answers Sources")
    };
    assert_eq!(said.len(), founded.len());
    for built in said {
        let source = Provenance::Commit(stamp(COMMIT));
        assert_eq!(built.source, source, "{}", built.program);
    }
}

#[test]
fn a_program_packed_outside_joins_a_bundle_only_with_its_commit() {
    let dir = tempfile::tempdir().unwrap();
    let offer = founding::catalog::Offer {
        id: "ada/poll".into(),
        title: "Poll".into(),
        summary: "asks a question".into(),
        needs: Vec::new(),
        roles: Vec::new(),
        view: None,
        packed: Some("polls".into()),
        params: None,
    };
    let code = dir.path().join(offer.code());
    let unstamped = module("poll");
    fs::write(&code, &unstamped).unwrap();
    let refused = founding::packed_outside(dir.path(), &offer).unwrap_err();
    assert!(refused.to_string().contains("poll.wasm names no commit"));
    let source = founding::Source {
        repo: "polls".into(),
        commit: COMMIT.into(),
    };
    let stamped = founding::embed_source(&unstamped, &source).unwrap();
    fs::write(&code, &stamped).unwrap();
    assert_eq!(
        founding::packed_outside(dir.path(), &offer).unwrap(),
        stamped
    );
}

#[test]
fn a_stamp_names_the_commit_and_one_commit_packs_one_set_of_bytes() {
    let built = tempfile::tempdir().unwrap();
    release(built.path());
    let at = |commit: &str| founding::pack(built.path(), "chat", None, &stamp(commit)).unwrap();
    let stamped = at(COMMIT);
    assert_eq!(at(COMMIT), stamped);
    assert_eq!(
        section(&stamped, founding::SOURCE_SECTION),
        [abi::encode(&stamp(COMMIT))]
    );
    let read = founding::interface(&stamped).unwrap();
    assert_eq!((read.code, read.source), (true, Some(stamp(COMMIT))));
    let unstamped = founding::strip_section(&stamped, founding::SOURCE_SECTION).unwrap();
    assert!(section(&unstamped, founding::SOURCE_SECTION).is_empty());
    assert_eq!(founding::interface(&unstamped).unwrap().source, None);
    let other = at("1bb4744a329b8848e797b299687df15fc8cd76b7");
    assert_ne!(other, stamped);
    let stripped = founding::strip_section(&other, founding::SOURCE_SECTION).unwrap();
    assert_eq!(stripped, unstamped, "the stamp is the only difference");
    let upper = COMMIT.to_uppercase();
    for commit in ["4cd69803", "dev", upper.as_str(), ""] {
        let refused = founding::embed_source(&unstamped, &stamp(commit));
        assert!(refused.is_err(), "{commit:?}");
    }
}
