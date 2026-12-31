//! A program packs with every part its crate wrote, and a founding holds the packed programs its
//! config names, wherever each was built.
use std::fmt::Debug;
use std::fs;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use abi::began::FIRST;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_role::{Capability, Genesis, Grants};
use pack::{
    Built, DESCRIBE_SECTION, SOURCE_SECTION, Source, VIEW_SECTION, WARNING_SECTION, section,
};
use parts::{PARTS, SCHEMA};
use program::requires::{Stated, StatedHalo};
use program::schema::{self, Calls, Table};
use program::since;
use program::tools::Tools;
use program::{Error, ExecCtx, Interface, Program, QueryCtx};
use wasm_encoder::{CustomSection, Module};

const COMMIT: &str = "4cd69803b2faa3996ce1ddadbbc9b1d6e7641133";

struct Bell;

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema, program::Described)]
#[tool_about("A bell anyone rings.")]
enum Op {
    #[tool_op(ends = at_once, description = "Ring the bell.")]
    Ring,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema, program::Described)]
#[tool_about("How often the bell rang.")]
enum Query {
    #[tool_query(description = "How often the bell rang.")]
    Rung,
}

impl Program for Bell {
    const NAME: &'static str = "bells/bell";
    type Op = Op;
    type Query = Query;
    type Reply = u64;
    const ENDS: &'static str = Op::ENDS;
    const TABLES: &'static [Table] = &[];
    const FILLS: &'static [&'static str] = &["bells"];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn calls() -> Option<Calls> {
        Some(Calls::new())
    }

    fn execute(_: &ExecCtx, _: Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, _: Query) -> Result<u64, Error> {
        Ok(0)
    }
}

// The bell as a caller knows it that sends it `O`.
struct Known<O>(PhantomData<O>);

impl<O: BorshSerialize + BorshDeserialize + Debug> Interface for Known<O> {
    const NAME: &'static str = <Bell as Program>::NAME;
    type Op = O;
    type Query = Query;
    type Reply = u64;
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Tolling {
    Ring,
    Toll,
}

struct Ringer<O>(PhantomData<O>);

impl<O> Program for Ringer<O>
where
    O: BorshSerialize + BorshDeserialize + BorshSchema + Debug + 'static,
{
    const NAME: &'static str = "bells/ringer";
    type Op = Op;
    type Query = Query;
    type Reply = u64;
    const ENDS: &'static str = Op::ENDS;
    const TABLES: &'static [Table] = &[];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn calls() -> Option<Calls> {
        schema::calls::<Self>(vec![schema::called::<Known<O>>()], Vec::new())
    }

    fn execute(_: &ExecCtx, _: Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, _: Query) -> Result<u64, Error> {
        Ok(0)
    }
}

fn module(tag: &str) -> Vec<u8> {
    marked(tag, FIRST)
}

fn marked(tag: &str, version: u64) -> Vec<u8> {
    let mut module = Module::new();
    module.section(&CustomSection {
        name: "tag".into(),
        data: tag.as_bytes().into(),
    });
    module.section(&CustomSection {
        name: "mark".into(),
        data: since::marked(version).to_vec().into(),
    });
    module.finish()
}

pub fn built(folder: &Path) {
    for name in ["bell", "bell.describe", "bell_view"] {
        fs::write(folder.join(format!("{name}.wasm")), module(name)).unwrap();
    }
    let written = parts::of::<Bell>("How to ring it.").unwrap();
    parts::write(folder, "bell", &written).unwrap();
}

pub fn pack(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pack"))
        .current_dir(folder)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn a_packed_program_carries_every_part_its_crate_wrote() {
    let folder = tempfile::tempdir().unwrap();
    built(folder.path());
    let args = [
        "--view",
        "bell_view.wasm",
        "--commit",
        COMMIT,
        "--repo",
        "bells",
        ".",
        "bell",
        "packed.wasm",
    ];
    let packed = pack(folder.path(), &args);
    assert!(packed.status.success(), "{packed:?}");
    let code = fs::read(folder.path().join("packed.wasm")).unwrap();
    for part in PARTS {
        let written = fs::read(folder.path().join(format!("bell.{}", part.name))).unwrap();
        let carried = section(&code, part.section).unwrap().unwrap_or_default();
        assert_eq!(carried, written, "{}", part.name);
    }
    assert_eq!(section(&code, "tag").unwrap(), Some(b"bell".to_vec()));
    assert_eq!(
        section(&code, VIEW_SECTION).unwrap(),
        Some(module("bell_view"))
    );
    assert_eq!(
        section(&code, DESCRIBE_SECTION).unwrap(),
        Some(module("bell.describe"))
    );
    let source = Source {
        repo: "bells".into(),
        commit: COMMIT.into(),
    };
    assert_eq!(
        section(&code, SOURCE_SECTION).unwrap(),
        Some(abi::encode(&source))
    );
    let id = abi::hex(pack::code_id(&code).unwrap().digest());
    let said = String::from_utf8(packed.stdout).unwrap();
    assert_eq!(said, format!("code id: {id} packed.wasm\n"));
}

#[test]
fn a_program_that_warns_carries_its_warning_module_and_is_refused_without_it() {
    let folder = tempfile::tempdir().unwrap();
    built(folder.path());
    let warned = ["--warns", ".", "bell", "packed.wasm"];
    let refused = pack(folder.path(), &warned);
    let said = String::from_utf8(refused.stderr).unwrap();
    assert!(!refused.status.success());
    assert!(said.contains("bell.warning.wasm"), "{said}");

    let warning = module("bell.warning");
    fs::write(folder.path().join("bell.warning.wasm"), &warning).unwrap();
    for (args, carried) in [(&warned[..], Some(warning)), (&warned[1..], None)] {
        let packed = pack(folder.path(), args);
        assert!(packed.status.success(), "{packed:?}");
        let code = fs::read(folder.path().join("packed.wasm")).unwrap();
        assert_eq!(section(&code, WARNING_SECTION).unwrap(), carried);
    }
}

#[test]
fn a_part_the_build_did_not_write_is_refused_by_its_name() {
    for part in PARTS {
        let folder = tempfile::tempdir().unwrap();
        built(folder.path());
        fs::remove_file(folder.path().join(format!("bell.{}", part.name))).unwrap();
        let refused = Built::read(folder.path(), "bell", None, false)
            .err()
            .unwrap();
        assert!(refused.to_string().contains(part.name), "{refused}");
    }
}

#[test]
fn a_stamp_names_a_repository_beside_its_commit() {
    let folder = tempfile::tempdir().unwrap();
    built(folder.path());
    let refused = pack(
        folder.path(),
        &["--commit", COMMIT, ".", "bell", "packed.wasm"],
    );
    let said = String::from_utf8(refused.stderr).unwrap();
    assert!(!refused.status.success());
    assert!(said.contains("--commit and --repo go together"), "{said}");
    assert!(!folder.path().join("packed.wasm").exists());
}

#[test]
fn a_founding_holds_a_program_built_in_another_repository() {
    let made = tempfile::tempdir().unwrap();
    let [built_in, config, packed, none, out] =
        ["built", "config", "packed", "none", "out"].map(|name| made.path().join(name));
    for folder in [&built_in, &config, &packed, &none] {
        fs::create_dir(folder).unwrap();
    }
    built(&built_in);
    let bell = Built::read(&built_in, "bell", None, false).unwrap();
    let source = Source {
        repo: "bells".into(),
        commit: COMMIT.into(),
    };
    let code = bell.pack(Some(&source)).unwrap();
    fs::write(packed.join("bell.wasm"), &code).unwrap();
    fs::write(config.join("bell.params"), b"").unwrap();
    fs::write(
        config.join("founding.toml"),
        "[[programs]]\nid = \"bells/bell\"\ncode = \"bell.wasm\"\nparams = \"bell.params\"\n",
    )
    .unwrap();
    fs::write(
        config.join("catalog.toml"),
        "[[programs]]\nid = \"bells/bell\"\npacked = \"bells\"\ntitle = \"Bell\"\nsummary = \"rings\"\n",
    )
    .unwrap();

    let found = |packed: &[PathBuf]| {
        let codes = pack::Codes {
            built: &none,
            packed,
            released: None,
        };
        pack::found(&config, codes, &out)
    };
    let refused = found(&[]).unwrap_err();
    assert!(refused.to_string().contains("bells/bell"), "{refused}");

    found(&[none.clone(), packed.clone()]).unwrap();
    assert_eq!(fs::read(out.join("bell.wasm")).unwrap(), code);
    assert!(out.join("bell.params").exists());
    for written in ["founding.toml", "catalog.toml"] {
        let written: toml::Table = fs::read_to_string(out.join(written))
            .unwrap()
            .parse()
            .unwrap();
        let roles = written["programs"][0]["roles"].as_array().unwrap();
        assert_eq!(roles, &[toml::Value::from("bells")]);
    }

    let from = std::slice::from_ref(&packed);
    fs::write(packed.join("bell.wasm"), module("bell")).unwrap();
    let refused = found(from).unwrap_err();
    assert!(refused.to_string().contains("not packed"), "{refused}");

    fs::write(packed.join("bell.wasm"), bell.pack(None).unwrap()).unwrap();
    let refused = found(from).unwrap_err();
    assert!(refused.to_string().contains("names no commit"), "{refused}");

    fs::write(packed.join("bell.wasm"), &code).unwrap();
    fs::remove_file(config.join("bell.params")).unwrap();
    let refused = found(from).unwrap_err();
    assert!(refused.to_string().contains("bell.params"), "{refused}");
}

#[test]
fn a_released_code_is_founded_in_place_of_the_one_built_beside_it() {
    let made = tempfile::tempdir().unwrap();
    let [built_in, config, here, released, out] =
        ["built", "config", "here", "released", "out"].map(|name| made.path().join(name));
    for folder in [&built_in, &config, &here, &released.join("bells")] {
        fs::create_dir_all(folder).unwrap();
    }
    built(&built_in);
    let bell = Built::read(&built_in, "bell", None, false).unwrap();
    let at = |commit: &str| {
        let source = Source {
            repo: "bells".into(),
            commit: commit.into(),
        };
        bell.pack(Some(&source)).unwrap()
    };
    let (new, sent) = (at(COMMIT), at(&"a".repeat(40)));
    let offer = "[[programs]]\nid = \"bells/bell\"\ntitle = \"Bell\"\nsummary = \"rings\"\n";
    fs::write(config.join("founding.toml"), "").unwrap();
    fs::write(config.join("catalog.toml"), offer).unwrap();
    fs::write(here.join("bell.wasm"), &new).unwrap();
    let found = || {
        let codes = pack::Codes {
            built: &here,
            packed: &[],
            released: Some(&released),
        };
        pack::found(&config, codes, &out)
    };

    found().unwrap();
    assert_eq!(fs::read(out.join("bell.wasm")).unwrap(), new);
    assert!(!out.join("by-hand.toml").exists());

    let steps = "\"bells/bell\" = [\"2 May 2026: its owner winds it once.\"]\n";
    fs::write(released.join("bells/bell.wasm"), &sent).unwrap();
    fs::write(released.join("by-hand.toml"), steps).unwrap();
    found().unwrap();
    assert_eq!(fs::read(out.join("bell.wasm")).unwrap(), sent);
    let told = fs::read_to_string(out.join("by-hand.toml")).unwrap();
    assert_eq!(told, steps, "a founder's script reads what the codes ask");
}

#[test]
fn what_runs_from_the_first_block_has_to_be_among_the_released_codes() {
    let made = tempfile::tempdir().unwrap();
    let [built_in, config, here, released, out] =
        ["built", "config", "here", "released", "out"].map(|name| made.path().join(name));
    for folder in [&built_in, &config, &here, &released.join("bells")] {
        fs::create_dir_all(folder).unwrap();
    }
    built(&built_in);
    let source = Source {
        repo: "bells".into(),
        commit: COMMIT.into(),
    };
    let bell = Built::read(&built_in, "bell", None, false).unwrap();
    let code = bell.pack(Some(&source)).unwrap();
    fs::write(here.join("bell.wasm"), &code).unwrap();
    fs::write(
        config.join("founding.toml"),
        "[[programs]]\nid = \"bells/bell\"\ncode = \"bell.wasm\"\n",
    )
    .unwrap();
    fs::write(
        config.join("catalog.toml"),
        "[[programs]]\nid = \"bells/bell\"\ntitle = \"Bell\"\nsummary = \"rings\"\n",
    )
    .unwrap();
    let found = |released: Option<&Path>| {
        let codes = pack::Codes {
            built: &here,
            packed: &[],
            released,
        };
        pack::found(&config, codes, &out)
    };

    found(None).unwrap();
    let refused = found(Some(&released)).unwrap_err();
    assert!(refused.to_string().contains("bells/bell"), "{refused}");

    fs::write(released.join("bells/bell.wasm"), &code).unwrap();
    found(Some(&released)).unwrap();

    let more = "[[programs]]\nid = \"bells/gong\"\nruns = \"bell\"\ntitle = \"Gong\"\nsummary = \"rings low\"\n";
    let catalog = fs::read_to_string(config.join("catalog.toml")).unwrap() + more;
    fs::write(config.join("catalog.toml"), catalog).unwrap();
    fs::write(released.join("bells/gong.wasm"), &code).unwrap();
    found(Some(&released)).unwrap();

    let later = Source {
        repo: "bells".into(),
        commit: COMMIT.chars().rev().collect(),
    };
    let another = bell.pack(Some(&later)).unwrap();
    fs::write(released.join("bells/gong.wasm"), another).unwrap();
    let refused = found(Some(&released)).unwrap_err();
    assert!(refused.to_string().contains("run one code"), "{refused}");
}

#[test]
fn an_app_no_channel_holds_asks_the_codes_beside_it_for_nothing_they_do_not_know() {
    let made = tempfile::tempdir().unwrap();
    let [built_in, config, here, released, out] =
        ["built", "config", "here", "released", "out"].map(|name| made.path().join(name));
    for folder in [&built_in, &config, &here, &released.join("bells")] {
        fs::create_dir_all(folder).unwrap();
    }
    built(&built_in);
    let packed = |name: &str| {
        let source = Source {
            repo: "bells".into(),
            commit: COMMIT.into(),
        };
        let built = Built::read(&built_in, name, None, false).unwrap();
        built.pack(Some(&source)).unwrap()
    };
    let ringer = |written: Result<parts::Written, String>| {
        for name in ["ringer", "ringer.describe"] {
            fs::write(built_in.join(format!("{name}.wasm")), module(name)).unwrap();
        }
        parts::write(&built_in, "ringer", &written.unwrap()).unwrap();
        packed("ringer")
    };
    fs::write(released.join("bells/bell.wasm"), packed("bell")).unwrap();
    fs::write(config.join("founding.toml"), "").unwrap();
    let offers = ["bell", "ringer"].map(|name| {
        format!("[[programs]]\nid = \"bells/{name}\"\ntitle = \"{name}\"\nsummary = \"rings\"\n")
    });
    fs::write(config.join("catalog.toml"), offers.concat()).unwrap();
    let found = || {
        let codes = pack::Codes {
            built: &here,
            packed: &[],
            released: Some(&released),
        };
        pack::found(&config, codes, &out)
    };

    let suits = ringer(parts::of::<Ringer<Op>>("How to have it rung."));
    fs::write(here.join("ringer.wasm"), &suits).unwrap();
    found().unwrap();
    assert_eq!(fs::read(out.join("ringer.wasm")).unwrap(), suits);

    let tolls = ringer(parts::of::<Ringer<Tolling>>("How to have it rung."));
    fs::write(here.join("ringer.wasm"), &tolls).unwrap();
    let refused = found().unwrap_err().to_string();
    let says_which = ["bells/ringer", "bells/bell", "Toll"];
    assert!(
        says_which.iter().all(|name| refused.contains(name)),
        "{refused}"
    );

    fs::write(released.join("bells/ringer.wasm"), &tolls).unwrap();
    found().unwrap();
}

#[test]
fn an_offer_packed_elsewhere_is_left_out_with_no_packed_folder_and_refused_with_one_that_lacks_it()
{
    let made = tempfile::tempdir().unwrap();
    let [config, none, out] = ["config", "none", "out"].map(|name| made.path().join(name));
    for folder in [&config, &none] {
        fs::create_dir(folder).unwrap();
    }
    fs::write(config.join("founding.toml"), "").unwrap();
    let offered = "[[programs]]\nid = \"bells/bell\"\npacked = \"bells\"\ntitle = \"Bell\"\nsummary = \"rings\"\n";
    fs::write(config.join("catalog.toml"), offered).unwrap();

    let found = |packed: &[PathBuf]| {
        let codes = pack::Codes {
            built: &none,
            packed,
            released: None,
        };
        pack::found(&config, codes, &out)
    };
    found(&[]).unwrap();
    let written = fs::read_to_string(out.join("catalog.toml")).unwrap();
    assert!(!written.contains("bells/bell"), "{written}");

    let refused = found(std::slice::from_ref(&none)).unwrap_err();
    assert!(refused.to_string().contains("bells/bell"), "{refused}");
}

#[test]
fn a_founding_lets_each_program_it_founds_ask_for_what_its_own_code_states() {
    let lanes = || Genesis {
        lanes: Vec::new(),
        grants: Vec::new(),
        optional: Vec::new(),
        for_owners: Vec::new(),
    };
    let bell = Stated {
        programs: vec!["bells/tower".into()],
        roles: vec!["scheduler".into()],
        halo: Some(StatedHalo {
            grants: vec![Capability::Submit],
            targets: vec!["blobs".into()],
            optional: vec![
                Capability::Http,
                Capability::Shell,
                Capability::Screen,
                Capability::Loopback,
                Capability::Command,
            ],
        }),
        fills: vec!["bells".into()],
        ..Stated::default()
    };
    let chime = Stated {
        halo: Some(StatedHalo {
            grants: Vec::new(),
            targets: Vec::new(),
            optional: Vec::new(),
        }),
        ..Stated::default()
    };
    let stated = [
        ("bells/bell".to_owned(), bell.clone()),
        ("bells/chime".to_owned(), chime),
        ("bells/offered".to_owned(), bell),
        ("bells/tower".to_owned(), Stated::default()),
    ];
    let founds = |id: &str| id != "bells/offered";
    let granted = pack::granted(lanes(), &stated, founds).unwrap();
    let row = Grants {
        grants: vec![Capability::Submit],
        targets: vec!["blobs".into()],
    };
    let bare = Grants {
        grants: Vec::new(),
        targets: Vec::new(),
    };
    assert_eq!(
        granted.grants,
        [
            ("bells/bell".to_owned(), row),
            ("bells/chime".to_owned(), bare)
        ],
        "a program the network is only offered may ask for nothing until a vote adds it"
    );
    assert_eq!(
        granted.optional,
        [(
            "bells/bell".to_owned(),
            vec![Capability::Http, Capability::Shell]
        )],
        "beside what it needs no program may ask for the screen, the pointer or the servers inside a computer"
    );
    let refused = pack::granted(granted, &stated, founds).unwrap_err();
    assert!(refused.to_string().contains("name grants"), "{refused}");
}

#[test]
fn a_schema_part_names_an_op_a_query_and_a_reply() {
    let bare = borsh::to_vec(&borsh::schema::BorshSchemaContainer::for_type::<u64>()).unwrap();
    for refused in [&b"\x05"[..], &bare, &[]] {
        assert!(pack::embed_part(&module("program"), SCHEMA, refused).is_err());
    }
}

#[test]
fn code_carries_the_version_its_host_calls_need_past_the_first_and_is_refused_with_no_mark() {
    let folder = tempfile::tempdir().unwrap();
    built(folder.path());
    let mut bell = Built::read(folder.path(), "bell", None, false).unwrap();
    let mut carried = |version| {
        bell.code = marked("bell", version);
        section(&bell.pack(None).unwrap(), since::SECTION).unwrap()
    };
    assert_eq!(carried(FIRST), None);
    assert_eq!(carried(FIRST + 3), Some(abi::encode(&(FIRST + 3))));
    bell.code = Module::new().finish();
    let refused = bell.pack(None).unwrap_err().to_string();
    assert!(refused.contains("no version mark"), "{refused}");
}
