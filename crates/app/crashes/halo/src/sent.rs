//! A report as an app writes it in JSON. Each part is one of a few words, digits, or a place in a source file,
//! and a field nobody named here refuses it whole, so nothing comes in that the person didn't read, and no
//! sentence of anybody's.
use abi::BlobId;
use abi::open::{Later, Open};
use crashes_contract::{
    DrawingRefusal, FRAME_REFUSED, Frame, LONGEST_PLACE, MOST_FRAMES, PLATFORMS, Ran, Report, TRAPS,
};
use program::{Error, invalid};
use serde::Deserialize;

/// The folders a build writes in the place of its own machine's. A path from any other root may name whoever
/// built the app.
const ROOTS: [&str; 6] = [
    "/app/", "/build/", "/cargo/", "/rustc/", "/sdk/", "/target/",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sent {
    app: String,
    on: String,
    program: Option<String>,
    commit: Option<String>,
    code: Option<String>,
    place: Option<String>,
    trap: String,
    #[serde(default)]
    stack: Vec<Step>,
    binary: Option<String>,
    refusal: Option<DrawingRefusal>,
    #[serde(default)]
    again: bool,
}

/// What came over the door: the report, and whether its sender sent it before and was never told that it came.
pub(crate) struct Sending {
    pub report: Report,
    pub again: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    function: Option<u32>,
    offset: Option<u64>,
}

fn is_hex(text: &str, digits: usize) -> bool {
    let is_lower_hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    text.len() == digits && text.bytes().all(is_lower_hex)
}

fn is_number(text: &str) -> bool {
    (1..=9).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// `<file>.rs:<line>`, of the letters paths of a build are written in.
fn is_place(text: &str) -> bool {
    let is_of_a_path =
        |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'_' | b'-' | b'+');
    let Some((file, line)) = text.rsplit_once(':') else {
        return false;
    };
    let is_a_file = file.ends_with(".rs") && file.bytes().all(is_of_a_path);
    let is_of_a_build = !file.starts_with('/') || ROOTS.iter().any(|root| file.starts_with(root));
    text.len() <= LONGEST_PLACE && is_a_file && is_of_a_build && is_number(line)
}

fn code(hex: &str) -> Result<BlobId, Error> {
    let bytes = abi::unhex(hex).and_then(|bytes| <[u8; 32]>::try_from(bytes).ok());
    let bytes = bytes.ok_or_else(|| invalid("code is the program's code, 64 hex digits"))?;
    Ok(BlobId::Sha256(bytes))
}

fn ran(
    program: Option<String>,
    commit: Option<String>,
    hex: Option<String>,
) -> Result<Option<Open<Ran>>, Error> {
    match (program, commit, hex) {
        (Some(program), Some(commit), Some(hex)) if is_hex(&commit, 40) => {
            let code = code(&hex)?;
            Ok(Some(Open::from(Ran {
                program,
                commit,
                code,
            })))
        }
        (Some(_), Some(_), Some(_)) => Err(invalid(
            "commit is the full commit the program's code was built from, 40 hex digits",
        )),
        (None, None, None) => Ok(None),
        _ => Err(invalid(
            "program, commit and code come together, or all three are null",
        )),
    }
}

pub(crate) fn sending(body: &[u8]) -> Result<Sending, Error> {
    let sent: Sent = serde_json::from_slice(body)
        .map_err(|error| invalid(format!("the body is no crash report: {error}")))?;
    let is_refused = sent.trap == FRAME_REFUSED;
    let has_no_trace = sent.place.is_none() & sent.stack.is_empty() & sent.binary.is_none();
    let has_long_path = sent
        .refusal
        .as_ref()
        .and_then(|refusal| refusal.at.as_ref())
        .is_some_and(|at| at.len() > 64);
    let wrong = [
        (
            is_refused != sent.refusal.is_some(),
            "frame_refused and refusal come together",
        ),
        (
            is_refused & !(sent.program.is_some() & has_no_trace),
            "a drawing refusal is of a program and has no place, stack or app binary",
        ),
        (
            has_long_path,
            "the position in a drawing has at most 64 child indices",
        ),
        (
            !is_hex(&sent.app, 40),
            "app is the full commit the app was built from, 40 hex digits",
        ),
        (
            !PLATFORMS.contains(&sent.on.as_str()),
            "on is macos, ios, linux, windows or web",
        ),
        (
            !TRAPS.contains(&sent.trap.as_str()),
            "trap is not one of the words the guide lists",
        ),
        (
            sent.place.as_ref().is_some_and(|place| !is_place(place)),
            "place is a line of a source file, like orders-view/src/table.rs:212, or null",
        ),
        (
            sent.stack.len() > MOST_FRAMES,
            "stack holds 64 frames at most, the innermost first",
        ),
        (
            sent.binary.as_ref().is_some_and(|id| !is_hex(id, 32)),
            "binary is the app's build id, 32 hex digits, or null",
        ),
    ];
    if let Some((_, says)) = wrong.into_iter().find(|(is_wrong, _)| *is_wrong) {
        return Err(invalid(says));
    }
    let step = |Step { function, offset }| Open::from(Frame { function, offset });
    let report = Report {
        app: sent.app,
        on: sent.on,
        program: ran(sent.program, sent.commit, sent.code)?,
        place: sent.place,
        trap: sent.trap,
        stack: sent.stack.into_iter().map(step).collect(),
        binary: sent.binary,
        refusal: Later(sent.refusal.map(Open::from)),
    };
    Ok(Sending {
        report,
        again: sent.again,
    })
}

#[test]
fn a_place_is_a_line_of_a_source_file_and_no_sentence() {
    for place in [
        "crates/app/pages/view/src/table.rs:212",
        "/rustc/8a2b3c/library/core/src/str/mod.rs:1",
        "/cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.0/src/window.rs:4042",
    ] {
        assert!(is_place(place), "{place}");
    }
    for no_place in [
        "",
        "table.rs",
        "table.rs:",
        "it is inside 'a' at table.rs:212",
        "table.rs:212:17",
        "table.rs:-1",
        "table.py:212",
        "표.rs:1",
        "/Users/ada/ducktape/src/table.rs:212",
        "/home/ada/ducktape/src/table.rs:212",
    ] {
        assert!(!is_place(no_place), "{no_place}");
    }
    let long = format!("{}.rs:1", "a".repeat(LONGEST_PLACE));
    assert!(!is_place(&long));
}
