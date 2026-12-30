//! What a person sees of a command before they approve it (`Op::ApproveCommand`).
use ::program::{Error, invalid};

use crate::{Command, MAX_NAME};

impl Command {
    /// Refused where the command, or the `name` a program calls it by, holds what the card a person agrees
    /// to would not show, or is another place than it reads as.
    pub fn shows_whole(&self, name: &str) -> Result<(), Error> {
        if !(1..=MAX_NAME).contains(&name.len()) {
            return Err(invalid(format!(
                "a command is approved under a name of 1 to {MAX_NAME} bytes, which the program calls it by"
            )));
        }
        let paths = [Some(&self.file), self.parts.as_ref(), Some(&self.folder)];
        let paths: Vec<&str> = paths.into_iter().flatten().map(String::as_str).collect();
        let words = self.words.iter().map(String::as_str);
        let mut said = paths.iter().copied().chain(words).chain([name]);
        if let Some(hiding) = said.find(|said| !shows(said)) {
            return Err(invalid(format!(
                "{hiding:?} holds a character that would not show on the card a person approves it by"
            )));
        }
        if let Some(path) = paths.iter().find(|path| !is_whole(path)) {
            return Err(invalid(format!(
                "{path:?} is no whole path: it starts with / and goes down folder by folder, with no . or .. and nothing empty on the way"
            )));
        }
        match self.connect.contains(&0) {
            true => Err(invalid(
                "no server answers at port 0: connect names each port from 1 to 65535",
            )),
            false => Ok(()),
        }
    }
}

fn shows(said: &str) -> bool {
    let bare = said.replace(['"', '\'', '\\'], "");
    bare.escape_debug().eq(bare.chars())
}

fn is_whole(path: &str) -> bool {
    let down = path.strip_prefix('/').map(|down| down.split('/'));
    down.is_some_and(|mut down| down.all(|part| !["", ".", ".."].contains(&part)))
}
