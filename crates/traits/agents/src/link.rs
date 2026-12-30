//! The path of a link to one conversation under the program that runs it, `<agent>/~<conversation>`,
//! of the screen where agents are set up, which is no agent's number, and of the one that takes on an
//! account to run as an agent.

pub const AGENTS: &str = "agents";
pub const TAKE_ON: &str = "create";

pub fn take_on(account: u64) -> [String; 2] {
    [TAKE_ON.to_owned(), account.to_string()]
}

pub fn path(agent: u64, conversation: u64) -> [String; 2] {
    [agent.to_string(), format!("~{conversation}")]
}

pub fn of<S: AsRef<str>>(path: &[S]) -> Option<(u64, u64)> {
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
        let path = path(21, 5280);
        assert_eq!(path, ["21", "~5280"]);
        assert_eq!(of(&path), Some((21, 5280)));
    }

    #[test]
    fn a_place_path_names_no_conversation_by_number() {
        assert_eq!(of(&["21", "chat", "general"]), None);
        assert_eq!(of(&["21", "chat"]), None);
        assert_eq!(of(&["21"]), None);
        assert_eq!(of(&["tech", "~5280"]), None);
        assert_eq!(of(&["21", "~"]), None);
    }
}
