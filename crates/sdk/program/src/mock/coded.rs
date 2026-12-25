//! Code a native test holds for whoever reads a program's interface: a module of the section its
//! types are written in, and nothing that runs.
use borsh::BorshSchema;

use crate::section::{CUSTOM, MODULE};
use crate::{Program, schema};

pub fn interface_code<P: Program>() -> Vec<u8>
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    let name = schema::SECTION.as_bytes();
    let interface = abi::encode(&schema::interface::<P>());
    let body = [leb(name.len()), name.to_vec(), interface].concat();
    [MODULE.to_vec(), vec![CUSTOM], leb(body.len()), body].concat()
}

fn leb(value: usize) -> Vec<u8> {
    let low = (value & 0x7f) as u8;
    match value >> 7 {
        0 => vec![low],
        rest => [vec![low | 0x80], leb(rest)].concat(),
    }
}
