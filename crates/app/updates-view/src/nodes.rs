//! What an app's code asks for on a node that this network does not allow it there yet, for the code
//! that runs and for the code an update brings, and how the votes that allow it stand (README).
use std::collections::BTreeMap;

use futures::future::try_join_all;
use hosting_view::Row;
use schedule_view::Reader;
use valset_contract::Pending;
use view::prelude::*;

use crate::pack;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Nodes {
    pub lacks: BTreeMap<String, Row>,
    pub voices: Vec<Vec<u8>>,
    pub needed: u64,
    pub motions: Vec<Pending>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Votes {
    pub cast: u64,
    pub mine_are_in: bool,
}

impl Nodes {
    pub fn votes(&self, row: &Row) -> Votes {
        let voters = |op: &halo_contract::Op| {
            let motion = hosting_view::motion(op);
            let pending = self.motions.iter().find(|held| held.motion == motion);
            pending.map_or(&[][..], |pending| pending.voters.as_slice())
        };
        let each: Vec<&[Vec<u8>]> = row.lacks.iter().map(voters).collect();
        let has_mine = |voters: &&[Vec<u8>]| self.voices.iter().all(|voice| voters.contains(voice));
        Votes {
            cast: each.iter().map(|voters| voters.len()).min().unwrap_or(0) as u64,
            mine_are_in: !self.voices.is_empty() && each.iter().all(has_mine),
        }
    }
}

pub async fn read(host: Host, reader: Reader) -> Result<Nodes, Error> {
    let (_, programs, _) = host.query(programs_contract::ask::Roster).await?;
    let runs = programs
        .into_iter()
        .map(|entry| (entry.program, schedule_view::code_id(&entry.code)))
        .collect();
    let lacks = lacking(&host, runs).await?;
    if lacks.is_empty() {
        return Ok(Nodes::default());
    }
    let (needed, motions) = pack::motions(&host, false).await?;
    Ok(Nodes {
        lacks,
        voices: schedule_view::voices(&host, &reader).await?,
        needed,
        motions,
    })
}

pub async fn lacking(
    host: &Host,
    codes: Vec<(String, String)>,
) -> Result<BTreeMap<String, Row>, Error> {
    let each = codes
        .iter()
        .map(|(program, code)| hosting_view::lacks(host, program, code));
    let rows = try_join_all(each).await?;
    let programs = codes.into_iter().map(|(program, _)| program);
    Ok(programs
        .zip(rows)
        .filter_map(|(program, row)| Some((program, row?)))
        .collect())
}
