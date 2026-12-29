//! For a model that is told its tools once and of no change to them after: the tools as they stand now.
use model_wire::{Message, Request, Tool, UserBlock};

/// The request with every change to its tools made in its list of them, and told of nowhere else.
pub fn as_they_stand(mut request: Request) -> Request {
    let mut tools = std::mem::take(&mut request.tools);
    for message in &mut request.messages {
        let Message::User { blocks } = message else {
            continue;
        };
        for block in blocks.iter() {
            if let UserBlock::Tools { defined, withdrawn } = block {
                change(&mut tools, defined, withdrawn);
            }
        }
        blocks.retain(|block| !matches!(block, UserBlock::Tools { .. }));
    }
    request.tools = tools;
    request
}

fn change(tools: &mut Vec<Tool>, defined: &[Tool], withdrawn: &[String]) {
    tools.retain(|tool| !withdrawn.contains(&tool.name));
    for tool in defined {
        match tools.iter_mut().find(|now| now.name == tool.name) {
            Some(now) => *now = tool.clone(),
            None => tools.push(tool.clone()),
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn tool(name: &str, description: &str) -> Tool {
        Tool {
            name: name.into(),
            description: description.into(),
            schema: serde_json::json!({ "type": "object" }),
        }
    }

    #[test]
    fn every_change_goes_into_the_one_list_and_is_told_of_nowhere_else() {
        let heard = |blocks: Vec<UserBlock>| Message::User { blocks };
        let hi = UserBlock::Text { text: "hi".into() };
        let changed = |defined: Vec<Tool>, withdrawn: &[&str]| UserBlock::Tools {
            defined,
            withdrawn: withdrawn.iter().map(|name| (*name).to_owned()).collect(),
        };
        let whole = tool("read", "Read it whole.");
        let again = tool("list", "List again.");
        let first = changed(vec![whole.clone(), tool("say", "Say.")], &["list"]);
        let second = changed(vec![again.clone()], &["say"]);
        let asked = Request {
            tools: vec![tool("list", "List."), tool("read", "Read.")],
            messages: vec![heard(vec![hi.clone(), first]), heard(vec![second])],
            ..Request::default()
        };
        let made = as_they_stand(asked);
        assert_eq!(made.tools, [whole, again]);
        assert_eq!(made.messages, [heard(vec![hi]), heard(Vec::new())]);
        assert_eq!(as_they_stand(made.clone()), made);
    }
}
