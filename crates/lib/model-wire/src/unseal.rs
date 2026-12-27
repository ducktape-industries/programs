//! The screenshots a request carries sealed to the model nodes, named by their blob: the node that
//! answers opens each and puts it back as its image where it was taken for the program, agent and
//! node the request names, or as words where it was not or the node can't open it.
use std::collections::{BTreeMap, BTreeSet};

use crate::Request;
use crate::named::{Named, named, put_back};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unsealed {
    Shot { bound: Vec<u8>, data: String },
    Words(String),
}

pub fn bound(program: &str, agent: u64, node: &str) -> Vec<u8> {
    format!("{program} {agent} {node}").into_bytes()
}

pub fn program_of(bound: &[u8]) -> Option<(&str, &[u8])> {
    let at = bound.iter().position(|byte| *byte == b' ')?;
    let program = std::str::from_utf8(&bound[..at]).ok()?;
    Some((program, &bound[at..]))
}

pub fn bound_as(program: &str, rest: &[u8]) -> Vec<u8> {
    [program.as_bytes(), rest].concat()
}

pub fn sealed(request: &Request) -> BTreeSet<String> {
    let blobs = named(request).into_iter().filter_map(|named| match named {
        Named::Sealed { blob, .. } => Some(blob),
        Named::Kept { .. } => None,
    });
    blobs.collect()
}

pub fn unseal(request: &mut Request, requester: &str, opened: &BTreeMap<String, Unsealed>) {
    put_back(request, |named| match named {
        Named::Sealed {
            blob, agent, node, ..
        } => {
            let unsealed = opened.get(blob)?;
            Some(shown_for(unsealed, blob, &bound(requester, *agent, node)))
        }
        Named::Kept { .. } => None,
    });
}

fn shown_for(unsealed: &Unsealed, blob: &str, asked: &[u8]) -> Result<String, String> {
    match unsealed {
        Unsealed::Shot { bound, data } if bound.as_slice() == asked => Ok(data.clone()),
        Unsealed::Shot { .. } => Err(format!(
            "screenshot {blob}: not shown, as it was taken for another program, agent or node than this call's"
        )),
        Unsealed::Words(text) => Err(text.clone()),
    }
}
