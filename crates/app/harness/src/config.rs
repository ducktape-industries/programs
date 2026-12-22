//! An agent's settings file: TOML front matter whose every key `Settings` reads, then the system
//! prompt as its body. Config is the part harness routes on; PromptConfig is the whole file read.

pub fn front_matter(text: &str) -> Option<&str> {
    let [open, front, close, _] = front_matter_parts(text).ok()?;
    Some(&text[..open.len() + front.len() + close.len()])
}

#[cfg(test)]
mod tests;
pub use harness_contract::config::*;
