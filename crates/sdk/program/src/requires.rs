//! What a program needs before it can work, stated in its own code: the id its screen and its callers
//! ask for, the roles and the programs it cannot run without, and what its node code is granted. The
//! [`SECTION`] section's readers pass over a statement, a kind and its bytes, whose kind is new to them.
use abi::role::halo::Capability;
use borsh::{BorshDeserialize, BorshSerialize};

use crate::{Error, Program, invalid};

pub const SECTION: &str = "ducktape.requires";

const ID: &str = "id";
const PROGRAM: &str = "program";
const ROLE: &str = "role";
const HALO: &str = "halo";

#[derive(Clone, Copy, Debug)]
pub struct Requires {
    pub programs: &'static [&'static str],
    pub roles: &'static [&'static str],
    pub halo: Option<Halo>,
}

impl Requires {
    pub const NONE: Requires = Requires {
        programs: &[],
        roles: &[],
        halo: None,
    };
}

#[derive(Clone, Copy, Debug)]
pub struct Halo {
    pub grants: &'static [Capability],
    pub targets: &'static [&'static str],
    pub optional: &'static [Capability],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stated {
    pub id: Option<String>,
    pub programs: Vec<String>,
    pub roles: Vec<String>,
    pub halo: Option<StatedHalo>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct StatedHalo {
    pub grants: Vec<Capability>,
    pub targets: Vec<String>,
    pub optional: Vec<Capability>,
}

pub fn of<P: Program>() -> Stated {
    Stated {
        id: Some(P::NAME.to_owned()),
        programs: owned(P::REQUIRES.programs),
        roles: owned(P::REQUIRES.roles),
        halo: P::REQUIRES.halo.map(|halo| StatedHalo {
            grants: halo.grants.to_vec(),
            targets: owned(halo.targets),
            optional: halo.optional.to_vec(),
        }),
    }
}

fn owned(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

pub fn write(stated: &Stated) -> Vec<u8> {
    let id = (stated.id.iter()).map(|id| (ID, abi::encode(id)));
    let programs = (stated.programs.iter()).map(|id| (PROGRAM, abi::encode(id)));
    let roles = (stated.roles.iter()).map(|role| (ROLE, abi::encode(role)));
    let halo = (stated.halo.iter()).map(|halo| (HALO, abi::encode(halo)));
    let statements: Vec<(&str, Vec<u8>)> = id.chain(programs).chain(roles).chain(halo).collect();
    abi::encode(&statements)
}

pub fn read(section: &[u8]) -> Result<Stated, Error> {
    let unread = |what: &str| invalid(format!("the {SECTION} section's {what} does not read"));
    let statements: Vec<(String, Vec<u8>)> =
        abi::decode(section).map_err(|_| unread("list of statements"))?;
    let mut stated = Stated::default();
    for (kind, bytes) in statements {
        match kind.as_str() {
            ID => stated.id = Some(abi::decode(&bytes).map_err(|_| unread("id"))?),
            PROGRAM => (stated.programs).push(abi::decode(&bytes).map_err(|_| unread("program"))?),
            ROLE => (stated.roles).push(abi::decode(&bytes).map_err(|_| unread("role"))?),
            HALO => stated.halo = Some(abi::decode(&bytes).map_err(|_| unread("halo"))?),
            _ => {}
        }
    }
    Ok(stated)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stated() -> Stated {
        Stated {
            id: Some("o/poll".into()),
            programs: vec!["o/files".into()],
            roles: vec!["scheduler".into()],
            halo: Some(StatedHalo {
                grants: vec![Capability::Submit],
                targets: vec!["blobs".into()],
                optional: vec![Capability::Screen],
            }),
        }
    }

    #[test]
    fn a_section_reads_back_as_it_was_stated() {
        assert_eq!(read(&write(&stated())).unwrap(), stated());
        assert_eq!(read(&write(&Stated::default())).unwrap(), Stated::default());
    }

    #[test]
    fn a_kind_written_after_the_reader_is_passed_over() {
        let mut statements: Vec<(String, Vec<u8>)> = abi::decode(&write(&stated())).unwrap();
        statements.insert(1, ("a later kind".into(), vec![9, 9]));
        assert_eq!(read(&abi::encode(&statements)).unwrap(), stated());
    }

    #[test]
    fn a_known_kind_that_does_not_decode_is_refused() {
        let broken = vec![("halo".to_owned(), vec![1u8])];
        assert!(read(&abi::encode(&broken)).is_err());
        assert!(read(&[7]).is_err());
    }
}
