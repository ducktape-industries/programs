//! The node-less screen export for the design canvas: each desktop and phone screen of the plan,
//! light and dark, for the app's renderer (`FORGE_SCREEN_EXPORT=<dir>`).
use super::{booted, change_screen, opened, refusal};
use crate::Forge;
use crate::api::Ask;
use crate::state::ChangeTab;
use view::methods::Query;
use view::testing::{Screen, TestAppContext, export_screens};

#[test]
fn export_forge_screens() {
    export_screens(
        "FORGE_SCREEN_EXPORT",
        "forge-screens",
        &SCREENS,
        |state| screen(state.strip_prefix("phone-").unwrap_or(state)),
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}

const fn desktop(name: &'static str, state: &'static str) -> Screen {
    Screen {
        name,
        state,
        width: 1180,
        height: 760,
        touch: false,
    }
}

const fn phone(name: &'static str, state: &'static str) -> Screen {
    Screen {
        name,
        state,
        width: 390,
        height: 844,
        touch: true,
    }
}

#[test]
fn the_blob_screen_opens_readme_from_the_code_tab() {
    let cx = screen("blob");
    assert_eq!(cx.interactivity("forge-tab-code").aria.selected, Some(true));
    assert!(cx.find("forge-blob-markdown").is_some(), "{:?}", cx.texts());
}

const SCREENS: [Screen; 24] = [
    desktop("01-repos", "repos"),
    desktop("02-repos-empty", "repos-empty"),
    desktop("03-repos-refused", "repos-refused"),
    desktop("04-code", "code"),
    desktop("05-blob", "blob"),
    desktop("06-commits", "commits"),
    desktop("07-commit", "commit"),
    desktop("08-refs", "refs"),
    desktop("09-settings", "settings"),
    desktop("10-changes", "changes"),
    desktop("11-change-conversation", "change-conversation"),
    desktop("12-change-files", "change-files"),
    desktop("13-editor", "editor"),
    desktop("14-editor-definition", "editor-definition"),
    desktop("15-editor-choices", "editor-choices"),
    desktop("16-editor-find", "editor-find"),
    desktop("17-editor-edit", "editor-edit"),
    desktop("18-editor-commit", "editor-commit"),
    phone("phone-repos", "phone-repos"),
    phone("phone-code", "phone-code"),
    phone("phone-commits", "phone-commits"),
    phone("phone-commit", "phone-commit"),
    phone("phone-changes", "phone-changes"),
    phone("phone-change", "phone-change-conversation"),
];

pub(super) const RUST_OID: &str = "c0dec0dec0dec0dec0dec0dec0dec0dec0dec0de";

const RUST: &str = r#"//! Where a node keeps its settings, read once at start.
use std::path::{Path, PathBuf};

/// A node's settings, as its file spells them.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub name: String,
    pub data: PathBuf,
    pub peers: Vec<String>,
}

/// Why a settings file could not be read.
#[derive(Debug)]
pub enum ConfigError {
    Missing(PathBuf),
    Malformed { line: usize, said: String },
}

impl Config {
    /// Reads the settings at `path`.
    pub fn load(path: &Path) -> Result<Config, ConfigError> {
        let text = std::fs::read_to_string(path)
            .map_err(|_| ConfigError::Missing(path.to_path_buf()))?;
        Config::parse(&text)
    }

    /// Reads settings from their text, one `key = value` a line.
    pub fn parse(text: &str) -> Result<Config, ConfigError> {
        let mut config = Config::default_for("node");
        for (index, line) in text.lines().enumerate() {
            let Some((key, value)) = line.split_once('=') else {
                let said = line.to_owned();
                return Err(ConfigError::Malformed { line: index + 1, said });
            };
            config.set(key.trim(), value.trim());
        }
        Ok(config)
    }

    fn default_for(name: &str) -> Config {
        let data = PathBuf::from("data");
        Config { name: name.to_owned(), data, peers: Vec::new() }
    }

    fn set(&mut self, key: &str, value: &str) {
        match key {
            "name" => self.name = value.to_owned(),
            "data" => self.data = PathBuf::from(value),
            "peer" => self.peers.push(value.to_owned()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse() {
        assert!(Config::parse("name = a").is_ok());
    }
}
"#;

pub(super) fn rust_blob() -> forge::Reply {
    forge::Reply::Blob {
        height: 1,
        blob: forge::BlobView {
            oid: RUST_OID.to_owned(),
            size: RUST.len() as u64,
            content: forge::Content::Text,
            range: forge::ByteRange {
                offset: 0,
                len: RUST.len() as u64,
            },
            bytes: RUST.as_bytes().to_vec(),
        },
    }
}

const POINTED_AT: (f32, f32) = (700., 552.);

pub(super) fn editor(state: &str) -> TestAppContext {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    cx.simulate_click("forge-ref-refs/heads/clean");
    cx.run_until_parked();
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    cx.simulate_click("forge-tree-README.md");
    cx.run_until_parked();
    cx.update(&view, |forge, _, cx| {
        forge.pick_tab(0, cx);
        forge.open_file(b"src/lib.rs".to_vec(), "1".repeat(40), cx);
        forge.pick_tab(1, cx);
        forge.open_file(b"src/config.rs".to_vec(), RUST_OID.to_owned(), cx);
    });
    cx.run_until_parked();
    cx.update(&view, |forge, _, cx| {
        let editor = forge.editor_here().cloned().expect("project's editor");
        let browsed = forge.head_oid();
        forge.layout.outline = true;
        editor.as_mut().line = Some(21);
        match state {
            "editor-definition" => {
                let rows: Vec<String> = RUST.split('\n').map(str::to_owned).collect();
                let opened = crate::resolve::Opened {
                    path: std::rc::Rc::from(&b"src/config.rs"[..]),
                    oid: std::rc::Rc::from(RUST_OID),
                    lines: std::rc::Rc::new(crate::blob::Lines { rows }),
                    items: std::rc::Rc::new(symbols::items(RUST)),
                };
                let pointed = crate::editor::Pointed {
                    line: 24,
                    word: 16..21,
                    at: POINTED_AT,
                };
                editor.update(cx, |editor, cx| {
                    editor.aim(Some(pointed), &opened, browsed, cx);
                });
            }
            "editor-choices" => {
                let rows: Vec<String> = RUST.split('\n').map(str::to_owned).collect();
                let lines = crate::blob::Lines { rows };
                let items = symbols::items(RUST);
                let found = crate::editor::definitions(
                    b"src/config.rs",
                    RUST_OID,
                    &lines,
                    &items,
                    "parse",
                    true,
                );
                editor.update(cx, |editor, cx| {
                    editor.go_to(found, POINTED_AT, "parse", cx);
                });
            }
            "editor-find" => {
                editor.update(cx, |editor, cx| {
                    editor.open_find(cx);
                    if let Some(field) = editor.find.as_mut() {
                        field.reset("config");
                    }
                    editor.found_at = 3;
                });
            }
            "editor-edit" | "editor-commit" => {
                forge.edit_file(cx);
                if let Some(edit) = editor.as_mut().edits.first_mut() {
                    edit.text.reset(
                        RUST.replace("peers: Vec::new()", "peers: vec![\"seed\".to_owned()]"),
                    );
                }
                if state == "editor-commit" {
                    forge.open_commit_form(cx);
                }
            }
            _ => {}
        }
        cx.notify();
    });
    cx.run_until_parked();
    cx
}

fn screen(state: &str) -> TestAppContext {
    match state {
        "repos" => booted("many").0,
        "repos-empty" => booted("empty").0,
        "repos-refused" => {
            let mut cx = TestAppContext::new();
            cx.host()
                .handle::<Ask>(|_| Err(refusal("refused-not-found")));
            cx.host()
                .handle::<Query<identity::Identity>>(|query| Ok(super::known(&query)));
            cx.open::<Forge>();
            cx.run_until_parked();
            cx
        }
        "code" => {
            let (mut cx, _) = opened("default");
            cx.simulate_click("forge-ref-picker");
            cx.run_until_parked();
            cx.simulate_click("forge-ref-refs/heads/clean");
            cx.run_until_parked();
            cx
        }
        "blob" => {
            let (mut cx, _) = opened("default");
            cx.simulate_click("forge-ref-picker");
            cx.run_until_parked();
            cx.simulate_click("forge-ref-refs/heads/clean");
            cx.run_until_parked();
            cx.simulate_click("forge-tab-code");
            cx.run_until_parked();
            cx.simulate_click("forge-tree-README.md");
            cx.run_until_parked();
            cx
        }
        "commits" => {
            let (mut cx, _) = opened("default");
            cx.simulate_click("forge-tab-commits");
            cx.run_until_parked();
            cx
        }
        "commit" => {
            let (mut cx, _) = opened("default");
            cx.simulate_click("forge-tab-commits");
            cx.run_until_parked();
            cx.simulate_click("forge-commit-26607f522099476177a45a8058a93108fba5a84d");
            cx.run_until_parked();
            cx
        }
        "refs" => {
            let (mut cx, _) = opened("default");
            cx.simulate_click("forge-tab-refs");
            cx.run_until_parked();
            cx
        }
        "settings" => {
            let (mut cx, _) = opened("default");
            cx.simulate_click("forge-tab-settings");
            cx.run_until_parked();
            cx
        }
        "changes" => {
            let (mut cx, _) = opened("default");
            cx.simulate_click("forge-tab-changes");
            cx.run_until_parked();
            cx
        }
        "change-conversation" => change_screen("reviewed", ChangeTab::Conversation).0,
        "change-files" => change_screen("reviewed", ChangeTab::Files).0,
        editor_state if editor_state.starts_with("editor") => editor(editor_state),
        other => panic!("no screen named {other}"),
    }
}
