//! What acp hears of Aside before it starts a turn.
use acp_adapter_trait::{Adapter, json};

use crate::AcpAdapterAside as It;

#[test]
fn there_is_no_local_install_line_and_no_step_can_call_a_tool_here() {
    let why = It::set_up("/Users/ada/agents/garden", "ducktape").unwrap_err();
    assert_eq!(why.code, program::code::WRONG_STATE);
    for word in ["keychain", crate::PROGRAM, "## Bring Aside here"] {
        assert!(why.message.contains(word), "{why}");
    }
    assert_eq!(It::about().files, ["aside"]);
    let another = json!({ "agentInfo": { "name": "Gardener" } });
    assert_eq!(It::opens(&another, ""), None);
    let step = json!({ "title": "ducktape: post", "rawInput": { "tool": "post" } });
    assert_eq!(It::calls(&step, "ducktape"), None);
}
