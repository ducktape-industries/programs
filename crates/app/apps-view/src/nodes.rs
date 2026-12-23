//! What the apps that run do on a node: which run on none, what the code of each asks for there that
//! this network does not allow it yet, and how the votes that allow it stand (README).
use std::collections::BTreeMap;

use abi::open::Open;
use futures::future::try_join_all;
use hosting_view::Row;
use schedule_view::Reader;
use valset_contract::Waiting;
use view::prelude::*;

use crate::pack;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Nodes {
    pub on_no_node: Vec<String>,
    pub lacks: BTreeMap<String, Row>,
    pub voices: Vec<Vec<u8>>,
    pub needed: u64,
    pub motions: Vec<Waiting>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Votes {
    pub cast: u64,
    pub mine_are_in: bool,
}

impl Nodes {
    pub fn votes(&self, row: &Row) -> Votes {
        let voters = |op: &halo_contract::Op| {
            let motion = Open::from(hosting_view::motion(op));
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
    let runs: Vec<(String, String)> = programs
        .into_iter()
        .map(|entry| (entry.program, schedule_view::code_id(&entry.code)))
        .collect();
    let on_no_node = on_no_node(&host, &runs).await?;
    let lacks = lacking(&host, runs).await?;
    if lacks.is_empty() {
        return Ok(Nodes {
            on_no_node,
            ..Nodes::default()
        });
    }
    let (needed, motions) = pack::motions(&host).await?;
    Ok(Nodes {
        on_no_node,
        lacks,
        voices: schedule_view::voices(&host, &reader).await?,
        needed,
        motions,
    })
}

async fn on_no_node(host: &Host, live: &[(String, String)]) -> Result<Vec<String>, Error> {
    let mut rows = Vec::new();
    let mut after = None;
    loop {
        let (_, page, next) = host
            .query(halo_contract::ask::GrantsOf { after, limit: None })
            .await?;
        rows.extend(page.into_iter().map(|row| row.program));
        match next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    rows.retain(|program| live.iter().any(|(runs, _)| runs == program));
    let slots = rows.into_iter().map(|program| async move {
        let asked = halo_contract::ask::SlotsOf {
            program: program.clone(),
            after: None,
            limit: Some(1),
        };
        let (_, slots, _) = host.query(asked).await?;
        Ok::<_, Error>(slots.is_empty().then_some(program))
    });
    Ok(try_join_all(slots).await?.into_iter().flatten().collect())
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
