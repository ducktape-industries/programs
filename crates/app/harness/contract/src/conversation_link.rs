//! The link that names one conversation by its number, `<agent>/~<conversation>`, beside the place
//! links `<agent>/<place>`: a place starts with a program's id, and no id starts with `~`. The list
//! of agents, where one is set up, is at [`AGENTS`], which is no agent's number.

pub const AGENTS: &str = "agents";

pub fn conversation_path(agent: u64, conversation: u64) -> [String; 2] {
    [agent.to_string(), format!("~{conversation}")]
}

pub fn conversation_of<S: AsRef<str>>(path: &[S]) -> Option<(u64, u64)> {
    let [agent, number] = path else {
        return None;
    };
    let conversation = number.as_ref().strip_prefix('~')?.parse().ok()?;
    Some((agent.as_ref().parse().ok()?, conversation))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_s_path_reads_back_as_its_agent_and_number() {
        let path = conversation_path(21, 5280);
        assert_eq!(path, ["21", "~5280"]);
        assert_eq!(conversation_of(&path), Some((21, 5280)));
    }

    #[test]
    fn a_place_path_names_no_conversation_by_number() {
        assert_eq!(conversation_of(&["21", "chat", "general"]), None);
        assert_eq!(conversation_of(&["21", "chat"]), None);
        assert_eq!(conversation_of(&["21"]), None);
        assert_eq!(conversation_of(&["tech", "~5280"]), None);
        assert_eq!(conversation_of(&["21", "~"]), None);
    }
}
