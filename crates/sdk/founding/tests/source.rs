//! tools/source-commit.sh, which names the commit a pack is stamped with.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn run(dir: &Path, program: &str, args: &[&str]) -> Output {
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

#[test]
fn a_checkout_names_its_commit_only_while_git_sees_no_change_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let ran = run(dir.path(), "git", args);
        assert!(ran.status.success(), "{ran:?}");
        String::from_utf8(ran.stdout).unwrap()
    };
    let named = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../tools/source-commit.sh"
    );
    let lock = dir.path().join("Cargo.lock");
    git(&["init", "--quiet"]);
    fs::write(&lock, "store").unwrap();
    git(&["add", "Cargo.lock"]);
    let commit = [
        "-c",
        "user.name=ada",
        "-c",
        "user.email=ada@example.com",
        "commit",
        "--quiet",
        "--message=lock",
    ];
    git(&commit);

    let clean = run(dir.path(), named, &[]);
    assert!(clean.status.success(), "{clean:?}");
    assert_eq!(clean.stdout, git(&["rev-parse", "HEAD"]).into_bytes());

    fs::write(&lock, "store 0.1.0").unwrap();
    let changed = run(dir.path(), named, &[]);
    assert!(!changed.status.success());
    assert!(changed.stdout.is_empty(), "{changed:?}");
    let said = String::from_utf8(changed.stderr).unwrap();
    assert!(said.contains(" M Cargo.lock"), "{said}");

    let outside = tempfile::tempdir().unwrap();
    let unversioned = run(outside.path(), named, &[]);
    assert!(!unversioned.status.success());
    assert!(unversioned.stdout.is_empty(), "{unversioned:?}");
}
