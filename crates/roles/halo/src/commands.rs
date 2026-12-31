//! What a person sees of a command before they approve it (`Op::ApproveCommand`), with the one place on
//! their own network it reaches where it has one (`Op::ApproveCommandThatReaches`).
use std::net::{Ipv4Addr, SocketAddrV4};

use ::program::{Error, invalid};
use abi::role::halo::ApprovedPlace;

use crate::{ApprovedCommand, Command, MAX_NAME, Op};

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

impl ApprovedCommand {
    /// The op by which its person approves it once more, with a file of this checksum and all else as it is.
    pub fn once_more(self, node: Vec<u8>, sha256: [u8; 32]) -> Op {
        let command = Command {
            sha256: Some(sha256),
            ..self.command
        };
        let (program, name) = (self.program, self.name);
        match self.reaches.0 {
            None => Op::ApproveCommand {
                node,
                program,
                name,
                command,
            },
            Some(reaches) => Op::ApproveCommandThatReaches {
                node,
                program,
                name,
                command,
                reaches,
            },
        }
    }
}

/// The place `reaches` names, refused where it reads as another than it is, such as `192.168.001.9:22`,
/// and where no private network gives its address out: the card says that it stands on the computer's own.
pub fn place_named(reaches: &str) -> Result<ApprovedPlace, Error> {
    let place: Option<SocketAddrV4> = reaches.parse().ok();
    let place = place.filter(|place| place.to_string() == reaches);
    let Some(place) = place.filter(|place| place.port() != 0) else {
        return Err(invalid(format!(
            "{reaches:?} is no place a command could reach: reaches is one IPv4 address and a TCP port of it, like 192.168.1.9:22, and no name"
        )));
    };
    if !is_private(*place.ip()) {
        return Err(invalid(format!(
            "{reaches:?} is no place on a computer's own network: reaches takes an address of 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16 or 100.64.0.0/10, like 192.168.1.9:22, and connect lets a command reach the internet"
        )));
    }
    Ok(ApprovedPlace {
        ip: place.ip().octets(),
        port: place.port(),
    })
}

/// Whether networks at home or in an office give the address out, or one laid over the internet does, which
/// takes them from the range providers share (`100.64.0.0/10`).
fn is_private(ip: Ipv4Addr) -> bool {
    let [first, second, ..] = ip.octets();
    ip.is_private() || (first, second & 0b1100_0000) == (100, 64)
}

/// `place` as [`place_named`] reads it, and as a card shows it.
pub fn place_said(place: ApprovedPlace) -> String {
    SocketAddrV4::new(place.ip.into(), place.port).to_string()
}

pub(crate) fn shows(said: &str) -> bool {
    let bare = said.replace(['"', '\'', '\\'], "");
    bare.escape_debug().eq(bare.chars())
}

pub(crate) fn is_whole(path: &str) -> bool {
    let down = path.strip_prefix('/').map(|down| down.split('/'));
    down.is_some_and(|mut down| down.all(|part| !["", ".", ".."].contains(&part)))
}
