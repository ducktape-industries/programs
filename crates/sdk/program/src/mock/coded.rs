//! Code a native test holds for whoever reads a program's interface: a module of the section its
//! types are written in, and nothing that runs.
use borsh::BorshSchema;
use borsh::schema::BorshSchemaContainer;

use crate::roster::Section;
use crate::section::{CUSTOM, MODULE, find};
use crate::{Program, schema};

pub fn interface_code<P: Program>() -> Vec<u8>
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    code_with(&schema::interface::<P>())
}

pub fn code_with(interface: &BorshSchemaContainer) -> Vec<u8> {
    let name = schema::SECTION.as_bytes();
    let interface = abi::encode(interface);
    let body = [leb(name.len()), name.to_vec(), interface].concat();
    [MODULE.to_vec(), vec![CUSTOM], leb(body.len()), body].concat()
}

/// What the programs role answers of `sections` in a code, for a test's stand-in for it.
pub fn carried_in(code: &[u8], sections: &[String]) -> Vec<Section> {
    let read = |name: &String| match find(code, name) {
        Some(payload) => Section::Read(payload.to_vec()),
        None => Section::Absent,
    };
    sections.iter().map(read).collect()
}

fn leb(value: usize) -> Vec<u8> {
    let low = (value & 0x7f) as u8;
    match value >> 7 {
        0 => vec![low],
        rest => [vec![low | 0x80], leb(rest)].concat(),
    }
}
