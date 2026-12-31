use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use abi::began::FIRST;
use parts::SCHEMA;
use program::since;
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
    module.section(&CustomSection {
        name: "mark".into(),
        data: since::marked(FIRST).to_vec().into(),
    });
    module.finish()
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
        if let Some(view) = founding::module(program).unwrap() {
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

fn bundle(built: &Path, out: &Path, source: &pack::Source, anchors: Option<&Path>) {
    let made = tempfile::tempdir().unwrap();
    let (config, here) = (made.path().join("config"), made.path().join("packed"));
    founding::config(built, anchors, &config).unwrap();
    founding::pack_offered(built, &here, source).unwrap();
    let packed: BTreeSet<_> = fs::read_dir(&here)
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(packed, offered_here());
    let codes = pack::Codes {
        built: &here,
        packed: &[],
        released: None,
    };
    pack::found(&config, codes, out).unwrap();
}

fn schema(program: &str) -> Vec<u8> {
    borsh::to_vec(&founding::schema(program).unwrap()).unwrap()
}

#[test]
fn the_bundle_holds_founded_programs_and_optional_agent_assets() {
    let built = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    release(built.path());
    bundle(built.path(), out.path(), &stamp(COMMIT), None);

    let procedure = fs::read(out.path().join(abi::founding::FILE)).unwrap();
    assert_eq!(procedure, module(founding::PROCEDURE));
    for (program, view) in founding::PROGRAMS {
        let packed = fs::read(out.path().join(format!("{program}.wasm"))).unwrap();
        assert_eq!(section(&packed, "tag"), [program.as_bytes().to_vec()]);
        assert_eq!(section(&packed, pack::VIEW_SECTION), [module(view)]);
        let describe = module(&format!("{program}.describe"));
        assert_eq!(section(&packed, pack::DESCRIBE_SECTION), [describe]);
        assert_eq!(section(&packed, SCHEMA.section), [schema(program)]);
    }
    for program in founding::WARNED {
        let packed = fs::read(out.path().join(format!("{program}.wasm"))).unwrap();
        let warning = module(&format!("{}.warning", program.replace('-', "_")));
        assert_eq!(section(&packed, pack::WARNING_SECTION), [warning]);
    }
    for program in founding::UNVIEWED {
        let packed = fs::read(out.path().join(format!("{program}.wasm"))).unwrap();
        assert_eq!(section(&packed, "tag"), [program.as_bytes().to_vec()]);
        assert!(section(&packed, pack::VIEW_SECTION).is_empty());
        let describe = module(&format!("{}.describe", program.replace('-', "_")));
        assert_eq!(section(&packed, pack::DESCRIBE_SECTION), [describe]);
        assert_eq!(section(&packed, SCHEMA.section), [schema(program)]);
    }
    let params = fs::read(out.path().join("forge.params")).unwrap();
    assert_eq!(
        abi::decode::<forge::Bounds>(&params).unwrap(),
        founding::forge_bounds()
    );
    for reads_for_a_member in ["chat.params", "conversations.params"] {
        let params = fs::read(out.path().join(reads_for_a_member)).unwrap();
        let proxies: Vec<String> = abi::decode(&params).unwrap();
        assert_eq!(proxies, [harness::PROGRAM], "{reads_for_a_member}");
    }
    let params = fs::read(out.path().join("programs.params")).unwrap();
    assert_eq!(
        abi::decode::<programs::Founding>(&params)
            .unwrap()
            .namespaces,
        ["ducktape-industries"]
    );
    let params = fs::read(out.path().join("files.params")).unwrap();
    let roots = files::paths::Roots::of(&params).unwrap();
    assert_eq!(roots, files::paths::Roots::new(founding::files_roots()));
    let hex: String = params.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(
        hex,
        "0400000004000000686f6d650101000600000073686172656400000400000063686174020101180000006475636b746170652d696e64757374726965732f63686174050000007061676573010101190000006475636b746170652d696e64757374726965732f7061676573"
    );
    let home = ["home".to_owned(), "ada".to_owned()];
    assert!(roots.is_namespace_root(&home));
    let params = fs::read(out.path().join("halo.params")).unwrap();
    let lanes = abi::decode::<halo::Genesis>(&params).unwrap();
    let founded = founding::founded().unwrap();
    let founds = |id: &str| founded.contains(&format!("id = \"{id}\"\n"));
    let stated = founding::stated().unwrap();
    assert_eq!(
        lanes,
        pack::granted(founding::halo_lanes(), &stated, founds).unwrap()
    );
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
            ("ducktape/halo", false)
        ]
    );
    let params = fs::read(out.path().join("crosspond.params")).unwrap();
    let crosspond: crosspond::Founding = abi::decode(&params).unwrap();
    assert!(crosspond.links.is_empty());
    assert!(crosspond.offered.is_empty());
    assert_eq!(crosspond.door.0, Some(crosspond::Position::Ask));

    let text = fs::read_to_string(out.path().join("founding.toml")).unwrap();
    let file: toml::Table = toml::from_str(&text).unwrap();
    let mut named: Vec<String> = ["programs", "blobs"]
        .iter()
        .flat_map(|list| file[*list].as_array().unwrap())
        .flat_map(|entry| ["code", "params"].map(|key| entry.get(key)))
        .flatten()
        .map(|path| path.as_str().unwrap().to_string())
        .collect();
    named.push("founding.toml".into());
    named.push(abi::founding::FILE.into());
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
    assert_eq!(text, founding::offered().unwrap());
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
    bundle(built.path(), out.path(), &source, Some(&anchors));
    let params = fs::read(out.path().join("crosspond.params")).unwrap();
    let crosspond: crosspond::Founding = abi::decode(&params).unwrap();
    let offered: Vec<&str> = crosspond
        .offered
        .iter()
        .map(|to| to.name.as_str())
        .collect();
    assert_eq!(offered, ["example"]);
}

fn offered_here() -> BTreeSet<String> {
    pack::catalog::offers(founding::CATALOG)
        .unwrap()
        .iter()
        .filter(|offer| offer.packed.is_none())
        .map(pack::catalog::Offer::code)
        .collect()
}

#[test]
fn one_program_packs_to_the_bytes_the_bundle_holds_for_it() {
    let built = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    release(built.path());
    let source = stamp(COMMIT);
    bundle(built.path(), out.path(), &source, None);
    let offered = offered_here();
    let viewed = founding::PROGRAMS.iter().map(|(program, _)| *program);
    let founded = viewed.chain(founding::UNVIEWED.iter().copied());
    for name in founded.chain(founding::VIEWS) {
        let file = format!("{name}.wasm");
        let path = out.path().join(&file);
        let packed = founding::pack(built.path(), name, &source).unwrap();
        if offered.contains(&file) {
            assert_eq!(packed, fs::read(path).unwrap());
        } else {
            assert!(!path.exists(), "{name} is not offered");
        }
    }
    assert_eq!(founding::module("chat").unwrap(), Some("chat_view"));
    assert_eq!(founding::module("files").unwrap(), Some("files_view"));
    assert_eq!(founding::module("pages").unwrap(), Some("pages_view"));
    assert_eq!(founding::module("awaits").unwrap(), None);
    assert_eq!(founding::module("compute").unwrap(), Some("compute_view"));
    for program in founding::UNFOUNDED {
        let view = founding::module(program).unwrap();
        let packed = founding::pack(built.path(), program, &source).unwrap();
        assert_eq!(section(&packed, "tag"), [program.as_bytes().to_vec()]);
        assert_eq!(
            section(&packed, pack::VIEW_SECTION),
            Vec::from_iter(view.map(module))
        );
        let file = format!("{program}.wasm");
        assert_eq!(out.path().join(&file).exists(), offered.contains(&file));
    }
    assert_eq!(
        founding::module("explorer-view").unwrap(),
        Some("explorer_view")
    );
    assert!(founding::module("chat-view").is_err());
    assert_eq!(
        founding::module("harness").unwrap(),
        Some("agents_work_view")
    );
    assert!(founding::pack(built.path(), "chat-view", &source).is_err());
}

const COMMIT: &str = "4cd69803b2faa3996ce1ddadbbc9b1d6e7641133";

fn stamp(commit: &str) -> pack::Source {
    pack::Source {
        repo: founding::REPO.into(),
        commit: commit.into(),
    }
}

#[test]
fn every_program_and_view_a_pack_holds_names_the_commit_it_was_built_from() {
    let built = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    release(built.path());
    bundle(built.path(), out.path(), &stamp(COMMIT), None);
    let mut named = Vec::new();
    for entry in fs::read_dir(out.path()).unwrap() {
        let file = entry.unwrap().file_name().into_string().unwrap();
        let program_or_view = file.ends_with(".wasm") && file != abi::founding::FILE;
        if program_or_view {
            let code = fs::read(out.path().join(&file)).unwrap();
            let source = section(&code, pack::SOURCE_SECTION);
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
    use programs::{Entry, Provenance, Query, Reply, Stored};
    let built = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    release(built.path());
    bundle(built.path(), out.path(), &stamp(COMMIT), None);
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
    let views = listed("blobs", "name");
    let genesis = programs::Genesis {
        programs: founded
            .iter()
            .map(|(program, code)| Entry {
                program: program.clone(),
                code: *code,
                params: Vec::new(),
            })
            .collect(),
        blobs: views
            .into_iter()
            .map(|(name, blob)| Stored { name, blob })
            .collect(),
        hooks: Vec::new(),
        roles: program::Roles::default(),
        founder: None,
        params: Vec::new(),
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
fn a_stamp_names_the_commit_and_one_commit_packs_one_set_of_bytes() {
    let built = tempfile::tempdir().unwrap();
    release(built.path());
    let at = |commit: &str| founding::pack(built.path(), "chat", &stamp(commit)).unwrap();
    let stamped = at(COMMIT);
    assert_eq!(at(COMMIT), stamped);
    assert_eq!(
        section(&stamped, pack::SOURCE_SECTION),
        [abi::encode(&stamp(COMMIT))]
    );
    let read = pack::interface(&stamped).unwrap();
    assert_eq!((read.code, read.source), (true, Some(stamp(COMMIT))));
    let unstamped = pack::strip_section(&stamped, pack::SOURCE_SECTION).unwrap();
    assert!(section(&unstamped, pack::SOURCE_SECTION).is_empty());
    assert_eq!(pack::interface(&unstamped).unwrap().source, None);
    let other = at("1bb4744a329b8848e797b299687df15fc8cd76b7");
    assert_ne!(other, stamped);
    let stripped = pack::strip_section(&other, pack::SOURCE_SECTION).unwrap();
    assert_eq!(stripped, unstamped, "the stamp is the only difference");
    let upper = COMMIT.to_uppercase();
    for commit in ["4cd69803", "dev", upper.as_str(), ""] {
        let refused = pack::embed_source(&unstamped, &stamp(commit));
        assert!(refused.is_err(), "{commit:?}");
    }
}
