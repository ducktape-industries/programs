//! An entry's address: the chain-less duck:// path ducklink writes
//! (`@ducktape-industries/chat/general`), taken in its one spelling only, and kept as its program and the
//! rest, so the entries of one program are read by their key.
use ::program::{Error, invalid};

pub(crate) struct Address {
    pub program: String,
    pub rest: String,
}

impl Address {
    pub fn key(&self) -> (String, String) {
        (self.program.clone(), self.rest.clone())
    }
}

fn split(address: &str) -> Option<(String, &str)> {
    let program = ducklink::program_of(address)?;
    let written_program = ducklink::path(&program, &[])?;
    match address.strip_prefix(&written_program)? {
        "" => Some((program, "")),
        slashed => Some((program, slashed.strip_prefix('/')?)),
    }
}

pub(crate) fn refused(address: &str) -> Error {
    let rest = split(address).map(|(_, rest)| rest);
    let broken = rest.filter(|rest| !rest.is_empty()).map(ducklink::tail);
    let rule = match broken {
        Some(Err(broken)) => format!(". {}", broken.sentence),
        _ => String::new(),
    };
    invalid(format!(
        "{address:?} is not a resource's duck:// path on this network in its one spelling, written without duck:// and the network, such as @ducktape-industries/chat/general or @ducktape-industries/pages/7{rule}"
    ))
}

pub(crate) fn read(address: &str) -> Result<Address, Error> {
    let (program, rest) = split(address).ok_or_else(|| refused(address))?;
    let respelled = spelled(&program, rest).ok_or_else(|| refused(address))?;
    if respelled != address {
        return Err(refused(address));
    }
    let rest = rest.to_owned();
    Ok(Address { program, rest })
}

pub(crate) fn spelled(program: &str, rest: &str) -> Option<String> {
    let segments = match rest.is_empty() {
        true => Vec::new(),
        false => ducklink::tail(rest).ok()?,
    };
    let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
    ducklink::path(program, &segments)
}
