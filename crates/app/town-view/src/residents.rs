//! What each agent says of itself in the village, `/home/<name>/town/resident.json`: taken only
//! from a plain file its own account owns, behind a guard that account alone writes past.
use std::collections::BTreeMap;

use files_contract::{EntryRow, NodeRow, Party};
use view::Host;
use view::prelude::Error;

use crate::directory::Agent;
use crate::resident::{MAX_MANIFEST_BYTES, Manifest};

/// Each agent's record, none where it has written none, or why the one it wrote is not taken.
pub type Records = BTreeMap<u64, Result<Option<Manifest>, String>>;

struct Paths {
    home: String,
    town: String,
    resident: String,
}

fn paths(name: &str) -> Option<Paths> {
    let apart = |c: char| c.is_control() || matches!(c, '/' | '\\');
    let unnamed = name.trim().is_empty() || name == "." || name == ".." || name.chars().any(apart);
    let home = format!("/home/{name}");
    (!unnamed).then(|| Paths {
        town: format!("{home}/town"),
        resident: format!("{home}/town/resident.json"),
        home,
    })
}

pub async fn records(host: Host, agents: Vec<Agent>) -> Result<Records, Error> {
    let mut records = Records::new();
    let mut homes = Vec::new();
    for agent in agents {
        match paths(&agent.name) {
            Some(paths) => homes.push((agent.account, paths)),
            None => {
                let refused = "Invalid resident account name".to_owned();
                records.insert(agent.account, Err(refused));
            }
        }
    }
    let asked = homes
        .iter()
        .flat_map(|(_, paths)| [&paths.home, &paths.town, &paths.resident])
        .cloned()
        .collect();
    let stand = host
        .query(files_contract::ask::Entries { paths: asked })
        .await?;
    for ((account, paths), stand) in homes.iter().zip(stand.chunks(3)) {
        let record = match stand {
            [home, town, Some(resident)] => {
                let parents = [(&paths.home, home), (&paths.town, town)];
                record(&host, *account, paths, parents, resident)
                    .await
                    .map(Some)
            }
            _ => Ok(None),
        };
        records.insert(*account, record);
    }
    Ok(records)
}

async fn record(
    host: &Host,
    account: u64,
    paths: &Paths,
    parents: [(&String, &Option<EntryRow>); 2],
    resident: &EntryRow,
) -> Result<Manifest, String> {
    let real = parents.iter().all(|(path, entry)| {
        let entry = entry.as_ref();
        entry.is_some_and(|entry| entry.path == **path && matches!(entry.node, NodeRow::Dir { .. }))
    });
    if !real {
        return Err("Resident ancestors must be real directories, not links".into());
    }
    if resident.path != paths.resident {
        return Err("Resident path is a symlink".into());
    }
    let NodeRow::File { file, size, exec } = &resident.node else {
        return Err("Resident is not a file".into());
    };
    let unfit = *exec || *size > MAX_MANIFEST_BYTES as u64;
    if unfit {
        return Err("Resident file is executable or too large".into());
    }
    owned(host, account, paths).await?;
    guarded(host, account, paths).await?;
    let bytes = file_reads::bytes(host, file).await.map_err(said)?;
    if bytes.len() as u64 != *size {
        return Err("Incomplete or inconsistent resident read".into());
    }
    Manifest::parse(&bytes, account)
}

async fn owned(host: &Host, account: u64, paths: &Paths) -> Result<(), String> {
    let me = Party::Account(account);
    let owner = async |path: &String| {
        let path = path.clone();
        host.query(files_contract::ask::Owner { path })
            .await
            .map_err(said)
    };
    if owner(&paths.home).await?.is_some_and(|owner| owner != me) {
        return Err("Home owner mismatch".into());
    }
    if owner(&paths.town).await? != Some(me.clone()) {
        return Err("Town folder owner mismatch".into());
    }
    if owner(&paths.resident).await? != Some(me) {
        return Err("Resident owner mismatch".into());
    }
    Ok(())
}

async fn guarded(host: &Host, account: u64, paths: &Paths) -> Result<(), String> {
    let path = paths.resident.clone();
    let guard = host
        .query(files_contract::ask::Guarded { path })
        .await
        .map_err(said)?
        .ok_or("Resident is unguarded; owner-guard the Town folder before saving")?;
    if ![&paths.home, &paths.town, &paths.resident].contains(&&guard) {
        return Err("Resident guard is outside this account's home".into());
    }
    let policy = host
        .query(ownership_contract::ask::Effective {
            program: files_contract::PROGRAM.into(),
            key: files_contract::guard_key(&guard),
        })
        .await
        .map_err(said)?
        .ok_or("No effective resident policy")?;
    let owner_alone = policy.owner == ownership_contract::Party::Account(account)
        && policy.write == ownership_contract::Writers::Owner
        && !policy.retired
        && policy.switched_to.is_none();
    match owner_alone {
        true => Ok(()),
        false => Err("Resident requires an active owner-only guard".into()),
    }
}

fn said(refusal: Error) -> String {
    refusal.to_string()
}
