//! The node-less screen dumps: one tree per screen of the plan, light and
//! dark, for the app's renderer (`ducktape-app --render-tree <json>`).
use super::{booted, change_screen, opened, refusal, roster_answer};
use crate::Forge;
use crate::api::Ask;
use crate::state::ChangeTab;
use view::Theme;
use view::methods::Query;
use view::testing::TestAppContext;

#[test]
fn export_forge_screens() {
    let Some(out) = ::view::testing::screens("FORGE_SCREEN_EXPORT", "forge-screens") else {
        return;
    };
    let mut manifest = Vec::new();
    for (index, state) in SCREENS.iter().enumerate() {
        for dark in [false, true] {
            let mut cx = screen(state);
            if dark {
                cx.set_global(Theme::dark());
            }
            let theme = if dark { "dark" } else { "light" };
            let name = format!("{:02}-{state}-{theme}", index + 1);
            std::fs::write(
                out.join(format!("{name}.json")),
                serde_json::to_vec(&cx.whole_frame()).unwrap(),
            )
            .unwrap();
            manifest.push(serde_json::json!({
                "name": name,
                "theme": theme,
                "width": 1180,
                "height": 760,
                "how": "TestAppContext + FakeHost over forge fixtures",
            }));
        }
    }
    std::fs::write(
        out.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
}

#[test]
fn the_blob_screen_opens_readme_from_the_code_tab() {
    let cx = screen("blob");
    assert_eq!(cx.interactivity("forge-tab-code").aria.selected, Some(true));
    assert!(cx.find("forge-blob-markdown").is_some(), "{:?}", cx.texts());
}

const SCREENS: [&str; 18] = [
    "repos",
    "repos-empty",
    "repos-refused",
    "code",
    "blob",
    "commits",
    "commit",
    "refs",
    "settings",
    "changes",
    "change-conversation",
    "change-files",
    "editor",
    "editor-definition",
    "editor-choices",
    "editor-find",
    "editor-edit",
    "editor-commit",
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

fn editor(state: &str) -> TestAppContext {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-ref-picker");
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
        forge.editor.outline = true;
        forge.editor.line = Some(21);
        match state {
            "editor-definition" => {
                let rows: Vec<String> = RUST.split('\n').map(str::to_owned).collect();
                let opened = crate::resolve::Opened {
                    path: std::rc::Rc::from(&b"src/config.rs"[..]),
                    oid: std::rc::Rc::from(RUST_OID),
                    lines: std::rc::Rc::new(crate::blob::Lines {
                        tokens: vec![Vec::new(); rows.len()],
                        rows,
                    }),
                    items: std::rc::Rc::new(symbols::items(RUST)),
                };
                forge.aim(
                    Some(crate::editor::Pointed {
                        line: 24,
                        word: 16..21,
                        at: POINTED_AT,
                    }),
                    &opened,
                    cx,
                );
            }
            "editor-choices" => {
                let rows: Vec<String> = RUST.split('\n').map(str::to_owned).collect();
                let lines = crate::blob::Lines {
                    tokens: vec![Vec::new(); rows.len()],
                    rows,
                };
                let items = symbols::items(RUST);
                let found = crate::editor::definitions(
                    b"src/config.rs",
                    RUST_OID,
                    &lines,
                    &items,
                    "parse",
                    true,
                );
                forge.go_to(found, POINTED_AT, "parse", cx);
            }
            "editor-find" => {
                forge.open_find(cx);
                if let Some(field) = forge.editor.find.as_mut() {
                    field.reset("config");
                }
                forge.editor.found_at = 3;
            }
            "editor-edit" | "editor-commit" => {
                forge.edit_file(cx);
                if let Some(edit) = forge.editor.edit.as_mut() {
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
        "repos" => booted("default").0,
        "repos-empty" => booted("empty").0,
        "repos-refused" => {
            let mut cx = TestAppContext::new();
            cx.host()
                .handle::<Ask>(|_| Err(refusal("refused-not-found")));
            cx.host()
                .handle::<Query<::chat::Chat>>(|query| Ok(roster_answer(query)));
            cx.host()
                .handle::<Query<identity::Identity>>(|_| Ok(super::no_accounts()));
            cx.open::<Forge>();
            cx.run_until_parked();
            cx
        }
        "code" => {
            let (mut cx, _) = opened("default");
            cx.simulate_click("forge-ref-picker");
            cx.simulate_click("forge-ref-refs/heads/clean");
            cx.run_until_parked();
            cx
        }
        "blob" => {
            let (mut cx, _) = opened("default");
            cx.simulate_click("forge-ref-picker");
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
