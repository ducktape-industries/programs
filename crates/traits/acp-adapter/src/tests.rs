//! The recorded versions of the trait, each grown only at its end, and the newest the types here; and the
//! line that sets an agent up.
use std::path::Path;
use std::process::Command;

use program::within::{Within, record};
use serde_json::json;

use crate::set_up::plain;
use crate::{Fetch, Line, Named, SHORTEST_LINE, System, at_home, files_in_a_line};

const FOLDER: &str = "/home/ada/agents/garden";
const BUILDS: [(System, &[Fetch]); 1] = [(
    System::LinuxX64,
    &[
        Fetch::whole("https://example.org/gardener.tgz", "5d27"),
        Fetch::package("https://example.org/spade.tgz", "f48f", "spade"),
    ],
)];

#[test]
fn each_version_grows_only_at_its_end_and_the_newest_is_the_trait() {
    let versions = Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
    pack::records::hold(crate::Op::records(), &record::<crate::Op>(), &versions);
}

#[test]
fn a_line_fetches_what_its_system_needs_and_signs_in_once_the_agent_is_in_its_place() {
    let sign_in = at_home(FOLDER, &format!("{FOLDER}/bin/gardener login"));
    let settings = json!({ "ask": "first" }).to_string();
    let line = Line::new(FOLDER, "Gardener", &BUILDS)
        .starts("gardener", &[("GARDEN", &settings)], "$d/gardener serve")
        .at_home(".garden/settings.json", &settings)
        .then(&sign_in)
        .text();
    let in_order = [
        "sh -c 'set -e; d=/home/ada/agents/garden; ",
        r#"echo "Gardener" > "$d/.set-up-for"; "#,
        r#"rm -rf "$d/new"; "#,
        r#""Linux x86_64") get https://example.org/gardener.tgz 5d27 . 0; "#,
        "get https://example.org/spade.tgz f48f spade 1; ;; *) ",
        "There is no Gardener for this system",
        r#""export GARDEN='\''{\"ask\":\"first\"}'\''""#,
        r#"> "$d/new/start/gardener"; chmod 755 "$d/new/start/gardener"; "#,
        r#"cd "$d"; rm -rf bin; mv new bin; "#,
        r#"> "$d/home/.garden/settings.json"; "#,
        "env -i HOME=/home/ada/agents/garden/home ",
        "/bin/gardener login'",
    ];
    let mut rest = line.as_str();
    for part in in_order {
        let at = rest.find(part);
        let at = at.unwrap_or_else(|| panic!("{part} is not next in: {rest}"));
        rest = &rest[at + part.len()..];
    }
    assert_eq!(rest, "");
    assert!(!line.contains(r"\\"), "{line}");
}

/// What the line that installs `name` says as it stops, in a folder for which there is nothing to fetch.
fn stops(folder: &Path, name: &str) -> String {
    let line = Line::new(folder.to_str().unwrap(), name, &[]).text();
    let ran = Command::new("sh").arg("-c").arg(line).output().unwrap();
    assert!(!ran.status.success());
    String::from_utf8(ran.stderr).unwrap()
}

#[test]
fn a_line_touches_no_folder_that_holds_anything_but_its_own_agent() {
    let home = tempfile::tempdir().unwrap();
    let theirs = home.path().join("new/beds.md");
    std::fs::create_dir(home.path().join("new")).unwrap();
    std::fs::write(&theirs, "dig").unwrap();
    let stopped = stops(home.path(), "Gardener");
    assert!(
        stopped.contains("holds something else than Gardener"),
        "{stopped}"
    );
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "dig");
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 1);

    let garden = home.path().join("agents/garden");
    for _ in ["at first", "a newer version"] {
        let goes_on = stops(&garden, "Gardener");
        assert!(
            goes_on.contains("There is no Gardener for this system"),
            "{goes_on}"
        );
    }
    let stopped = stops(&garden, "Cook");
    assert!(
        stopped.contains("holds something else than Cook"),
        "{stopped}"
    );
}

#[test]
fn a_folder_that_a_shell_would_read_as_more_than_a_path_is_refused() {
    assert_eq!(plain(FOLDER), Ok(FOLDER));
    for folder in [
        "agents/garden",
        "/",
        "/home/ada/../bo",
        "/home/ada/a garden",
        "/home/ada/$(id)",
        "/home/ada/garden'",
        "/home/ada/garden/",
        "",
    ] {
        assert!(plain(folder).is_err(), "{folder:?}");
    }
}

#[test]
fn a_step_is_a_call_only_where_its_input_is_that_call_and_nothing_beside_it() {
    let words = Named {
        server: "of",
        tool: "tool",
        arguments: "with",
    };
    let read = |input| words.read(&json!({ "rawInput": input }), "ducktape");
    let called = read(json!({ "of": "ducktape", "tool": "post", "with": { "text": "dry" } }));
    let called = called.expect("it is a call");
    assert_eq!(called.tool, "post");
    assert_eq!(called.arguments, Some(br#"{"text":"dry"}"#.to_vec()));
    for input in [
        json!(null),
        json!({}),
        json!({ "of": "elsewhere", "tool": "post", "with": {} }),
        json!({ "of": "ducktape", "tool": "post" }),
        json!({ "of": "ducktape", "tool": "post", "with": "rm beds.md" }),
        json!({ "of": "ducktape", "tool": "post", "with": {}, "line": "rm beds.md" }),
    ] {
        assert_eq!(read(input.clone()), None, "{input}");
    }
}

#[test]
fn the_files_of_an_answer_leave_room_in_its_line_for_the_words() {
    let mib = 1024 * 1024;
    for longest in [2 * mib, SHORTEST_LINE, 16 * mib] {
        let files = files_in_a_line(longest);
        let as_base64 = files.div_ceil(3) * 4;
        assert!(as_base64 + mib <= longest, "{files} of {longest}");
    }
}
