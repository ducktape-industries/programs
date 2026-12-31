//! A run's own steps, run in order over a build line that outlives each run, as a node runs them:
//! which crates cargo builds again once a commit, a command or a folder changed between two runs.
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde_json::{Value, json};
use tempfile::TempDir;

use super::{FORGE, offer, read};
use crate::steps;

pub(super) const BUILD: &str =
    r#""$CARGO" build --offline --workspace --message-format=json > "$OUT/built""#;

pub(super) struct Machine {
    folder: TempDir,
}

impl Machine {
    pub(super) fn new() -> Machine {
        let machine = Machine {
            folder: tempfile::tempdir().unwrap(),
        };
        fs::create_dir(machine.origin()).unwrap();
        machine.git(&["init", "--quiet"]);
        machine.git(&["config", "uploadpack.allowAnySHA1InWant", "true"]);
        machine.writes(
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"one\", \"two\"]\n",
        );
        for name in ["one", "two"] {
            let manifest = format!("[package]\nname = \"{name}\"\nedition = \"2024\"\n");
            machine.writes(&format!("{name}/Cargo.toml"), &manifest);
            machine.writes(&format!("{name}/src/lib.rs"), "pub const AT: u8 = 1;\n");
        }
        machine
    }

    pub(super) fn on_a_disk_that_shares(shares: bool) -> Machine {
        use std::os::unix::fs::PermissionsExt;
        let machine = Machine::new();
        let asked = if shares { "shift" } else { "exit 1" };
        let cp = format!(
            "#!/bin/sh\ncase $1 in --reflink=always) {asked} ;; esac\nexec /bin/cp \"$@\"\n"
        );
        fs::create_dir(machine.programs()).unwrap();
        fs::write(machine.programs().join("cp"), cp).unwrap();
        let runs = fs::Permissions::from_mode(0o755);
        fs::set_permissions(machine.programs().join("cp"), runs).unwrap();
        machine
    }

    fn programs(&self) -> PathBuf {
        self.folder.path().join("programs")
    }

    pub(super) fn origin(&self) -> PathBuf {
        self.folder.path().join("origin")
    }

    pub(super) fn tree(&self) -> PathBuf {
        self.folder.path().join("tree")
    }

    pub(super) fn empties(&self) {
        fs::remove_dir_all(self.tree().join("cache")).unwrap();
    }

    pub(super) fn git(&self, args: &[&str]) -> String {
        let ran = (Command::new("git").args(args).current_dir(self.origin()))
            .output()
            .unwrap();
        assert!(ran.status.success(), "git {args:?}: {ran:?}");
        String::from_utf8(ran.stdout).unwrap().trim().to_owned()
    }

    pub(super) fn writes(&self, path: &str, text: &str) {
        let at = self.origin().join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }

    pub(super) fn commit(&self) -> String {
        self.git(&["add", "--all"]);
        let author = ["-c", "user.name=a", "-c", "user.email=a@b"];
        let commit = ["commit", "--quiet", "--message", "a change"];
        self.git(&[author, commit].concat());
        self.git(&["rev-parse", "HEAD"])
    }

    pub(super) fn built(&self, commit: &str, command: &str) -> BTreeSet<String> {
        self.ran(json!({
            "command": ["sh", "-ec", command],
            "workdir": "app",
            "inputs": [{"path": "app", "forge": {"repo": "app", "commit": commit}}],
        }))
    }

    pub(super) fn goes(&self, mut body: Value) -> Result<(), String> {
        let tree = self.tree();
        for folder in ["work", "out", "unfetched"] {
            let _ = fs::remove_dir_all(tree.join(folder));
            fs::create_dir_all(tree.join(folder)).unwrap();
        }
        for folder in ["cache", "git", "sources"] {
            fs::create_dir_all(tree.join(folder)).unwrap();
        }
        body["env"] = json!({"CARGO": env!("CARGO")});
        body["toolchain"] = json!("rust");
        let of_the_toolchain = [
            ("CARGO_HOME", tree.join("cache/cargo")),
            ("CARGO_NET_GIT_FETCH_WITH_CLI", "true".into()),
            ("CARGO_TARGET_DIR", tree.join("cache/target")),
        ];
        let path = std::env::var("PATH").unwrap();
        let path = format!("{}:{path}", self.programs().display());
        let read = read(body).unwrap();
        let run = steps::steps("1-1".into(), &read, 7, &offer(), Some(FORGE)).unwrap();
        for step in &run.steps {
            let env = step.env.iter().map(|(name, value)| {
                let value = match value.starts_with("duck://") {
                    true => self.origin().display().to_string(),
                    false => value.replace("${TREE}", &tree.display().to_string()),
                };
                (name, value)
            });
            let toolchain = (of_the_toolchain.iter()).filter(|_| step.toolchain.is_some());
            let ran = (Command::new(&step.argv[0]).args(&step.argv[1..]))
                .envs(toolchain.map(|(name, value)| (name, value)))
                .envs(env)
                .env("PATH", &path)
                .current_dir(tree.join(step.workdir.as_deref().unwrap_or_default()))
                .output()
                .unwrap();
            if !ran.status.success() {
                return Err(format!("{:?}: {ran:?}", step.argv));
            }
        }
        Ok(())
    }

    pub(super) fn ran(&self, body: Value) -> BTreeSet<String> {
        self.goes(body).unwrap();
        let said = fs::read_to_string(self.tree().join("out/built")).unwrap();
        let messages = said
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap());
        messages
            .filter(|message| message["reason"] == "compiler-artifact")
            .filter(|message| message["fresh"] == false)
            .map(|message| message["target"]["name"].as_str().unwrap().to_owned())
            .collect()
    }
}

pub(super) fn crates(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn a_run_builds_again_only_the_crate_a_commit_changed() {
    let machine = Machine::new();
    let first = machine.commit();
    assert_eq!(machine.built(&first, BUILD), crates(&["one", "two"]));
    machine.writes("two/src/lib.rs", "pub const AT: u8 = 2;\n");
    let second = machine.commit();
    assert_eq!(machine.built(&second, BUILD), crates(&["two"]));
    assert_eq!(machine.built(&second, BUILD), crates(&[]));
}

#[test]
fn a_file_an_older_commit_holds_is_built_again_after_a_newer_one() {
    let machine = Machine::new();
    let older = machine.commit();
    machine.writes("one/src/lib.rs", "pub const AT: u8 = 2;\n");
    let newer = machine.commit();
    machine.built(&older, BUILD);
    assert_eq!(machine.built(&newer, BUILD), crates(&["one"]));
    assert_eq!(machine.built(&older, BUILD), crates(&["one"]));
}

#[test]
fn a_file_the_last_command_built_otherwise_and_put_back_is_built_again() {
    let machine = Machine::new();
    let commit = machine.commit();
    let otherwise = format!(
        "cp one/src/lib.rs was; echo 'pub const AT: u8 = 2;' > one/src/lib.rs; {BUILD}; \
         cp was one/src/lib.rs"
    );
    machine.built(&commit, &otherwise);
    assert_eq!(machine.built(&commit, BUILD), crates(&["one"]));
    assert_eq!(machine.built(&commit, BUILD), crates(&[]));
}

#[test]
fn a_run_with_no_forge_input_leaves_no_time_for_the_next_to_give_back() {
    let machine = Machine::new();
    let commit = machine.commit();
    machine.built(&commit, BUILD);
    let origin = machine.origin();
    let otherwise = format!(
        "git clone --quiet {} app; cd app; echo 'pub const AT: u8 = 2;' > one/src/lib.rs; {BUILD}",
        origin.display()
    );
    machine.ran(json!({"command": ["sh", "-ec", otherwise]}));
    assert_eq!(machine.built(&commit, BUILD), crates(&["one", "two"]));
}

fn with_counted_records() -> Machine {
    let machine = Machine::new();
    machine.writes(
        "one/build.rs",
        "fn main() {\n    let records = std::fs::read_dir(\"records\").unwrap().count();\n    \
         println!(\"cargo::rustc-env=RECORDS={records}\");\n}\n",
    );
    for record in ["one/records/a", "one/records/b", "one/records/c"] {
        machine.writes(record, "");
    }
    machine
}

#[test]
fn a_crate_that_counted_a_file_the_last_command_added_is_built_again() {
    let machine = with_counted_records();
    let commit = machine.commit();
    let adds_a_record = format!("cp -p one/records/a one/records/d; {BUILD}");
    machine.built(&commit, &adds_a_record);
    assert!(machine.built(&commit, BUILD).contains("one"));
    assert_eq!(machine.built(&commit, BUILD), crates(&[]));
}

#[test]
fn a_crate_that_counted_a_file_named_oddly_is_built_again_once_it_is_gone() {
    let machine = with_counted_records();
    machine.writes("one/records/\"d\"\t\\", "");
    let full = machine.commit();
    machine.built(&full, BUILD);
    fs::remove_file(machine.origin().join("one/records/\"d\"\t\\")).unwrap();
    let fewer = machine.commit();
    assert!(machine.built(&fewer, BUILD).contains("one"));
}

#[test]
fn a_crate_whose_build_script_reads_a_folder_is_built_again_once_that_folder_loses_a_file() {
    let machine = with_counted_records();
    let full = machine.commit();
    machine.built(&full, BUILD);
    assert_eq!(machine.built(&full, BUILD), crates(&[]));
    fs::remove_file(machine.origin().join("one/records/b")).unwrap();
    let fewer = machine.commit();
    assert!(machine.built(&fewer, BUILD).contains("one"));
}

#[test]
fn a_crate_is_built_again_once_a_symlink_in_it_names_another_file() {
    let machine = Machine::new();
    machine.writes("one/src/lib.rs", "mod shared;\n");
    machine.writes("shared/a.rs", "");
    machine.writes("shared/b.rs", "const _: u8 = 1;\n");
    let link = machine.origin().join("one/src/shared.rs");
    std::os::unix::fs::symlink("../../shared/a.rs", &link).unwrap();
    let to_a = machine.commit();
    machine.built(&to_a, BUILD);
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink("../../shared/b.rs", &link).unwrap();
    let to_b = machine.commit();
    assert_eq!(machine.built(&to_b, BUILD), crates(&["one"]));
}
