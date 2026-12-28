//! A build line that is new, was emptied or fetched earlier builds with no word to the repository of a
//! git dependency that another run of the same repository fetched, and nothing that run's command left
//! there, or a branch that is gone, stops or changes what a later one builds.
use std::collections::BTreeSet;
use std::fs;

use serde_json::json;

use super::times::{BUILD, Machine, crates};

fn depended_on() -> Machine {
    let depended_on = Machine::new();
    depended_on.writes(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"three\"]\n",
    );
    depended_on.writes(
        "three/Cargo.toml",
        "[package]\nname = \"three\"\nedition = \"2024\"\n",
    );
    depended_on.writes("three/src/lib.rs", "pub const AT: u8 = 1;\n");
    depended_on
}

fn depends(machine: &Machine, on: &Machine, commit: &str) -> String {
    let origin = on.origin();
    let manifest = format!(
        "[package]\nname = \"two\"\nedition = \"2024\"\n\n[dependencies]\n\
         three = {{ git = \"file://{}\", rev = \"{commit}\" }}\n",
        origin.display()
    );
    machine.writes("two/Cargo.toml", &manifest);
    machine.commit()
}

fn fetching() -> String {
    BUILD.replace("--offline ", "")
}

fn built_reading_its_line(machine: &Machine, commit: &str, command: &str) -> BTreeSet<String> {
    machine.ran(json!({
        "command": ["sh", "-ec", command],
        "workdir": "app",
        "cache": {"line": "app", "writes": false},
        "inputs": [{"path": "app", "forge": {"repo": "app", "commit": commit}}],
    }))
}

#[test]
fn an_emptied_build_line_builds_from_the_newest_fetch_a_run_of_its_repository_kept() {
    let every = crates(&["one", "two", "three"]);
    let machine = Machine::new();
    let depended_on = depended_on();
    let first = depends(&machine, &depended_on, &depended_on.commit());
    assert_eq!(machine.built(&first, &fetching()), every);
    machine.empties();
    assert_eq!(machine.built(&first, BUILD), every);
    depended_on.writes("three/src/lib.rs", "pub const AT: u8 = 2;\n");
    let second = depends(&machine, &depended_on, &depended_on.commit());
    assert_eq!(
        machine.built(&second, &fetching()),
        crates(&["two", "three"])
    );
    machine.empties();
    assert_eq!(machine.built(&second, BUILD), every);
}

#[test]
fn a_run_that_only_reads_its_build_line_keeps_what_it_fetched_for_the_next() {
    let every = crates(&["one", "two", "three"]);
    let machine = Machine::new();
    let depended_on = depended_on();
    let commit = depends(&machine, &depended_on, &depended_on.commit());
    assert_eq!(
        built_reading_its_line(&machine, &commit, &fetching()),
        every
    );
    machine.empties();
    assert_eq!(built_reading_its_line(&machine, &commit, BUILD), every);
}

#[test]
fn a_build_line_that_fetched_earlier_gets_what_a_later_run_fetched() {
    let machine = Machine::new();
    let depended_on = depended_on();
    let first = depends(&machine, &depended_on, &depended_on.commit());
    machine.built(&first, &fetching());
    let [line, aside] = ["cache", "aside"].map(|folder| machine.tree().join(folder));
    fs::rename(&line, &aside).unwrap();
    depended_on.writes("three/src/lib.rs", "pub const AT: u8 = 2;\n");
    let second = depends(&machine, &depended_on, &depended_on.commit());
    built_reading_its_line(&machine, &second, &fetching());
    machine.empties();
    fs::rename(&aside, &line).unwrap();
    assert_eq!(machine.built(&second, BUILD), crates(&["two", "three"]));
}

#[test]
fn a_branch_that_gave_its_name_to_a_folder_of_branches_stops_no_later_fetch() {
    let every = crates(&["one", "two", "three"]);
    let machine = Machine::new();
    let depended_on = depended_on();
    let at = depended_on.commit();
    depended_on.git(&["branch", "fix"]);
    machine.built(&depends(&machine, &depended_on, &at), &fetching());
    depended_on.git(&["branch", "--delete", "--force", "fix"]);
    depended_on.git(&["branch", "fix/again"]);
    depended_on.writes("three/src/lib.rs", "pub const AT: u8 = 2;\n");
    let second = depends(&machine, &depended_on, &depended_on.commit());
    machine.empties();
    assert_eq!(machine.built(&second, &fetching()), every);
    machine.empties();
    assert_eq!(machine.built(&second, BUILD), every);
}

#[test]
fn other_code_a_command_wrote_over_a_dependencys_reaches_no_later_run() {
    let every = crates(&["one", "two", "three"]);
    for then in ["", "echo $at > shallow"] {
        let machine = Machine::new();
        let depended_on = depended_on();
        let first = depends(&machine, &depended_on, &depended_on.commit());
        machine.built(&first, &fetching());
        depended_on.writes("three/src/lib.rs", "pub const AT: u8 = 2;\n");
        let at = depended_on.commit();
        let second = depends(&machine, &depended_on, &at);
        let ruins = format!(
            "{}\nat={at}\ncd \"$CARGO_HOME\"/git/db/*\n\
             object() {{ git rev-parse \"$1\" | sed 's,^..,objects/&/,'; }}\n\
             other=$(echo 'not rust' | git hash-object -w --stdin)\n\
             cp -f \"$(object $other)\" \"$(object $at:three/src/lib.rs)\"\n{then}",
            fetching()
        );
        machine.built(&second, &ruins);
        machine.empties();
        assert_eq!(machine.built(&first, BUILD), every);
        machine.empties();
        assert_eq!(machine.built(&second, &fetching()), every, "{then}");
        machine.empties();
        assert_eq!(machine.built(&second, BUILD), every);
    }
}
