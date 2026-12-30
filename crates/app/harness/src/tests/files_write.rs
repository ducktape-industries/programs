//! What a tool of files would leave an agent run from is judged before it is sent: a write of the
//! agent's own settings that would stop it never reaches files.
use super::*;

fn stat(chain: &MockChain, path: &str) -> Option<files::EntryInfo> {
    let files::Reply::Stat { entry, .. } = chain
        .query(
            files::PROGRAM,
            &files::Query::Stat {
                path: path.into(),
                at: None,
            },
        )
        .unwrap()
    else {
        panic!()
    };
    entry
}

#[test]
fn an_agent_is_refused_a_write_of_its_own_settings_that_would_stop_it() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("in-place", "speak Korean", Some(WINDOW));
    let before = stat(chain, CONFIG).unwrap();
    let base = abi::hex(super::network::head(chain).digest());
    let made_up = "+++\nmodel = \"m\"\nvoice_language = \"ko\"\n+++\nYou are Scout.\n";
    let edit = json!({ "before": "max_tokens", "insert": "voice_language = \"ko\"\n" });
    chain.at(3, 0);
    model_says(
        chain,
        json!([
            tool_use(
                "whole",
                "files_write",
                json!({ "path": CONFIG, "content": made_up, "base": base })
            ),
            tool_use(
                "part",
                "files_edit",
                json!({ "path": CONFIG, "edits": [edit] })
            ),
        ]),
        "tool_use",
    );
    for call in ["whole", "part"] {
        let_call_run(chain, call);
        let (text, failed) = result_of(chain, thread, call);
        assert!(failed, "{call}: {text}");
        assert!(
            text.contains("would stop you") && text.contains("voice_language"),
            "{call}: {text}"
        );
    }
    assert_eq!(stat(chain, CONFIG).unwrap(), before, "the file stands");
}
