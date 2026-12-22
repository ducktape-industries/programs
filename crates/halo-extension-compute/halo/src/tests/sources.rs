//! A build line that is new, or was emptied, builds with no word to the repository of a git dependency
//! that an earlier run of the same repository fetched.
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

#[test]
fn an_emptied_build_line_builds_from_the_newest_fetch_a_run_of_its_repository_kept() {
    let fetching = BUILD.replace("--offline ", "");
    let every = crates(&["one", "two", "three"]);
    let machine = Machine::new();
    let depended_on = depended_on();
    let first = depends(&machine, &depended_on, &depended_on.commit());
    assert_eq!(machine.built(&first, &fetching), every);
    machine.empties();
    assert_eq!(machine.built(&first, BUILD), every);
    depended_on.writes("three/src/lib.rs", "pub const AT: u8 = 2;\n");
    let second = depends(&machine, &depended_on, &depended_on.commit());
    assert_eq!(machine.built(&second, &fetching), crates(&["two", "three"]));
    machine.empties();
    assert_eq!(machine.built(&second, BUILD), every);
}
