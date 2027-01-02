//! A forge input: how much of it forge sends, whose copy the command gets, and what git tells the
//! server of it when the command fetches there itself.
use std::process::Command;

use serde_json::json;

use super::times::{BUILD, Machine, crates};

fn deep(machine: &Machine, commit: &str, command: &str) {
    machine.ran(json!({
        "command": ["sh", "-ec", format!("{command}\n{BUILD}")],
        "workdir": "app",
        "inputs": [{"path": "app", "forge": {"repo": "app", "commit": commit, "depth": 1}}],
    }));
}

fn kept(machine: &Machine) -> String {
    let last = ["rev-parse", "--quiet", "--verify", "refs/fetched/last"];
    let said = (Command::new("git").args(last))
        .current_dir(machine.tree().join("git/app.git"))
        .output()
        .unwrap();
    String::from_utf8(said.stdout).unwrap().trim().to_owned()
}

fn two_commits(machine: &Machine) -> [String; 2] {
    let first = machine.commit();
    machine.writes("two/src/lib.rs", "pub const AT: u8 = 2;\n");
    [first, machine.commit()]
}

fn says_unfetched(machine: &Machine) -> bool {
    machine.tree().join("unfetched/source").exists()
}

#[test]
fn a_fetch_that_brings_no_commit_leaves_its_mark_and_a_command_that_fails_leaves_none() {
    let machine = Machine::new();
    let commit = machine.commit();
    let run = |commit: &str, command: &str| {
        machine.goes(json!({
            "command": ["sh", "-c", command],
            "inputs": [{"path": "app", "forge": {"repo": "app", "commit": commit}}],
        }))
    };
    run(&"0".repeat(40), "true").unwrap_err();
    assert!(says_unfetched(&machine));
    run(&commit, "exit 3").unwrap_err();
    assert!(!says_unfetched(&machine));
}

#[test]
fn a_command_that_fetches_in_its_input_is_sent_only_what_the_input_lacks() {
    let machine = Machine::new();
    let [placed, _] = two_commits(&machine);
    let fetching = format!(
        "GIT_TRACE_PACKET=\"$OUT/told\" git fetch --quiet origin HEAD\n\
         grep --quiet 'fetch> have {placed}' \"$OUT/told\"\n{BUILD}"
    );
    assert_eq!(machine.built(&placed, &fetching), crates(&["one", "two"]));
}

#[test]
fn a_depth_is_cut_from_the_nodes_store_once_that_holds_the_repository() {
    let machine = Machine::new();
    let [first, second] = two_commits(&machine);
    let cut = "test \"$(git rev-list --count HEAD)\" = 1";
    deep(&machine, &second, cut);
    assert_eq!(kept(&machine), "");
    machine.built(&first, BUILD);
    assert_eq!(kept(&machine), first);
    deep(&machine, &second, cut);
    assert_eq!(kept(&machine), second);
}

#[test]
fn a_whole_branch_beside_a_depth_comes_through_the_nodes_store() {
    let machine = Machine::new();
    let [first, second] = two_commits(&machine);
    let target = json!({"branch": "main", "commit": first});
    machine.ran(json!({
        "command": ["sh", "-ec", format!("git rev-list origin/main | grep {first}\n{BUILD}")],
        "workdir": "app",
        "inputs": [{"path": "app", "forge":
            {"repo": "app", "commit": second, "depth": 1, "target": target}}],
    }));
    assert_eq!(kept(&machine), first);
}

#[test]
fn a_depth_is_the_same_checkout_whether_or_not_the_disk_shares_the_stores_copy() {
    for (shares, older) in [(true, "test -n"), (false, "test -z")] {
        let machine = Machine::on_a_disk_that_shares(shares);
        let [first, second] = two_commits(&machine);
        machine.built(&first, BUILD);
        let checkout = format!(
            "test \"$(git rev-list HEAD refs/placed/commit)\" = {second}\n\
             test -z \"$(git status --porcelain)\"\n\
             {older} \"$(echo {first} | git cat-file --batch-check | grep -v missing)\""
        );
        deep(&machine, &second, &checkout);
    }
}

#[test]
fn a_command_that_ruins_its_checkouts_objects_ruins_no_other_runs() {
    let machine = Machine::new();
    let [_, second] = two_commits(&machine);
    let whole = "test \"$(git rev-list --count HEAD)\" = 2\ngit fsck --full";
    let ruin = "chmod -R u+w .git/objects\n\
                find .git/objects -type f -exec sh -c 'for at; do : > \"$at\"; done' _ {} +";
    machine.built(&second, &format!("{whole}\n{ruin}\n{BUILD}"));
    machine.built(&second, &format!("{whole}\n{BUILD}"));
}
