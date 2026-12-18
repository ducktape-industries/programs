//! An entry's address: the chain-less duck:// path ducklink writes (`chat/general`,
//! `@ducktape-industries/pages/7`), taken in its one spelling only, and kept as its program and the
//! rest, so a program's rename finds the entries that name it by their key.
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

pub(crate) fn refused(address: &str) -> Error {
    invalid(format!(
        "{address:?} is not a resource's duck:// path on this network in its one spelling, written without duck:// and the network, such as chat/general or @ducktape-industries/pages/7"
    ))
}

pub(crate) fn read(address: &str) -> Result<Address, Error> {
    let program = ducklink::program_of(address).ok_or_else(|| refused(address))?;
    let written_program = ducklink::path(&program, &[]).ok_or_else(|| refused(address))?;
    let after_program = address
        .strip_prefix(&written_program)
        .ok_or_else(|| refused(address))?;
    let rest = match after_program {
        "" => String::new(),
        slashed => slashed
            .strip_prefix('/')
            .ok_or_else(|| refused(address))?
            .to_owned(),
    };
    let respelled = spelled(&program, &rest).ok_or_else(|| refused(address))?;
    if respelled != address {
        return Err(refused(address));
    }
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
