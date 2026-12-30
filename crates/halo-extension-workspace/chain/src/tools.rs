//! The tools an agent has on a computer, by the names it calls them by: what each is doing, how the
//! arguments it wrote are read, and what one call says of itself in a line.
use ::program::{Error, invalid, wrong_state};
use serde_json::{Map, Value};
use workspace_trait::{Does, Tool as Named};

use crate::{NO_SCREEN, Tool};

pub(crate) const TOOLS: [(&str, &str); 7] = [
    ("bash", "running a command"),
    ("stop", "stopping a command"),
    ("read", "reading a file"),
    ("write", "writing a file"),
    ("edit", "editing a file"),
    ("grep", "searching files"),
    ("glob", "searching files"),
];
const SHOWN: usize = 80;

pub(crate) fn all() -> Vec<Named> {
    let named = TOOLS.iter().map(|(name, doing)| Named {
        name: (*name).to_owned(),
        doing: (*doing).to_owned(),
    });
    named.collect()
}

pub(crate) fn read(name: &str, input: &[u8]) -> Result<Tool, Error> {
    let input: Value = serde_json::from_slice(input)
        .map_err(|fault| invalid(format!("the arguments of {name} are no JSON: {fault}")))?;
    let named = Map::from_iter([(name.to_owned(), input)]);
    serde_json::from_value(Value::Object(named)).map_err(|fault| invalid(fault.to_string()))
}

/// Refuses what no computer hands an agent.
pub(crate) fn offered(tool: &Tool) -> Result<(), Error> {
    match tool.at_the_screen() {
        true => Err(wrong_state(NO_SCREEN)),
        false => Ok(()),
    }
}

pub(crate) fn does(name: &str, tool: &Tool) -> Does {
    let of = match tool {
        Tool::Bash { command, .. } => Some(command.clone()),
        Tool::Stop { id } => Some(format!("command {id}")),
        Tool::Read { path, .. } | Tool::Write { path, .. } | Tool::Edit { path, .. } => {
            Some(path.clone())
        }
        Tool::Grep { pattern, .. } | Tool::Glob { pattern, .. } => Some(pattern.clone()),
        _ => None,
    };
    let of = of.map_or_else(String::new, |of| format!(": {}", in_a_line(&of)));
    let goes_on = matches!(
        tool,
        Tool::Bash {
            background: true,
            ..
        }
    );
    Does {
        about: format!("workspace {name}{of}"),
        goes_on,
        sealed: false,
    }
}

fn in_a_line(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let shown: String = line.chars().take(SHOWN).collect();
    match shown.len() < line.len() {
        true => format!("{shown}…"),
        false => shown,
    }
}
