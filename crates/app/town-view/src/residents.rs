//! What each agent says of itself in the village, `town/resident.json` in the home files keeps for
//! its account: taken only from a plain file that account owns, behind a guard it alone writes past.
use std::collections::BTreeMap;

use files_contract::{EntryRow, NodeRow, Party};
use futures::future::join_all;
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

fn paths(home: String) -> Paths {
    Paths {
        town: format!("{home}/town"),
        resident: format!("{home}/town/resident.json"),
        home,
    }
}

pub async fn records(host: Host, agents: Vec<Agent>) -> Result<Records, Error> {
    let accounts: Vec<u64> = agents.iter().map(|agent| agent.account).collect();
    let mut records: Records = accounts
        .iter()
        .map(|account| (*account, Ok(None)))
        .collect();
    let asked = files_contract::ask::Homes {
        accounts: accounts.clone(),
    };
    let kept = host.query(asked).await?;
    let homes: Vec<(u64, Paths)> = accounts
        .into_iter()
        .zip(kept)
        .filter_map(|(account, home)| Some((account, paths(home?))))
        .collect();
    let asked = homes
        .iter()
        .flat_map(|(_, paths)| [&paths.home, &paths.town, &paths.resident])
        .cloned()
        .collect();
    let stand = host
        .query(files_contract::ask::Entries { paths: asked })
        .await?;
    let host = &host;
    let read = homes.iter().zip(stand.chunks(3));
    let read = read.map(|((account, paths), stand)| async move {
        let record = match stand {
            [home, town, Some(resident)] => {
                let parents = [(&paths.home, home), (&paths.town, town)];
                let told = record(host, *account, paths, parents, resident);
                told.await.map(Some)
            }
            _ => Ok(None),
        };
        (*account, record)
    });
    records.extend(join_all(read).await);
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
    let bytes = async { file_reads::bytes(host, file).await.map_err(said) };
    let (owned, guarded, bytes) = futures::join!(
        owned(host, account, paths),
        guarded(host, account, paths),
        bytes,
    );
    owned.and(guarded)?;
    let bytes = bytes?;
    if bytes.len() as u64 != *size {
        return Err("Incomplete or inconsistent resident read".into());
    }
    Manifest::parse(&bytes, account)
}

async fn owned(host: &Host, account: u64, paths: &Paths) -> Result<(), String> {
    let me = Party::Account(account);
    let owner = |path: &String| host.query(files_contract::ask::Owner { path: path.clone() });
    let (home, town, resident) = futures::try_join!(
        owner(&paths.home),
        owner(&paths.town),
        owner(&paths.resident),
    )
    .map_err(said)?;
    if home.is_some_and(|owner| owner != me) {
        return Err("Home owner mismatch".into());
    }
    if town.as_ref() != Some(&me) {
        return Err("Town folder owner mismatch".into());
    }
    if resident != Some(me) {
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
