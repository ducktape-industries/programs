//! What each agent says of itself in the village, `town/resident.json` in the home files keeps for
//! its account: taken only from a plain file that account owns, behind a guard it alone writes past.
use std::collections::BTreeMap;

use files_trait::{EntryInfo, Node};
use futures::future::try_join_all;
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
    let host = &host;
    let read = agents.into_iter().map(|agent| async move {
        let record = said_of_itself(host, agent.account).await?;
        Ok((agent.account, record))
    });
    try_join_all(read)
        .await
        .map(|read| read.into_iter().collect())
}

async fn said_of_itself(
    host: &Host,
    account: u64,
) -> Result<Result<Option<Manifest>, String>, Error> {
    let Some(home) = host.query(files_trait::ask::Home { account }).await? else {
        return Ok(Ok(None));
    };
    let paths = paths(home);
    let (home, town, resident) = futures::try_join!(
        file_reads::stands(host, &paths.home),
        file_reads::stands(host, &paths.town),
        file_reads::stands(host, &paths.resident),
    )?;
    let Some(resident) = resident else {
        return Ok(Ok(None));
    };
    let parents = [(&paths.home, &home), (&paths.town, &town)];
    let told = record(host, account, &paths, parents, &resident);
    Ok(told.await.map(Some))
}

async fn record(
    host: &Host,
    account: u64,
    paths: &Paths,
    parents: [(&String, &Option<EntryInfo>); 2],
    resident: &EntryInfo,
) -> Result<Manifest, String> {
    let real = parents.iter().all(|(path, entry)| {
        let entry = entry.as_ref();
        entry.is_some_and(|entry| entry.path == **path && matches!(entry.node, Node::Dir { .. }))
    });
    if !real {
        return Err(say!(resident_ancestors_must_be_real).into());
    }
    if resident.path != paths.resident {
        return Err(say!(resident_path_is_symlink).into());
    }
    let Node::File { file, size, exec } = &resident.node else {
        return Err(say!(resident_is_not_file).into());
    };
    let unfit = *exec || *size > MAX_MANIFEST_BYTES as u64;
    if unfit {
        return Err(say!(resident_file_is_executable_or).into());
    }
    guarded(host, account, paths).await?;
    let bytes = file_reads::bytes(host, file).await.map_err(said)?;
    if bytes.len() as u64 != *size {
        return Err(say!(incomplete_or_inconsistent_resident_read).into());
    }
    Manifest::parse(&bytes, account)
}

/// Whether the account alone writes its record: behind a guard it put in its own home, whose policy lets
/// nobody else in.
async fn guarded(host: &Host, account: u64, paths: &Paths) -> Result<(), String> {
    let path = paths.resident.clone();
    let guards = host.query(files_trait::ask::Guards { path });
    let guard =
        (guards.await.map_err(said)?.counts).ok_or(say!(resident_is_unguarded_owner_guard))?;
    if ![&paths.home, &paths.town, &paths.resident].contains(&&guard.path) {
        return Err(say!(resident_guard_is_outside_this).into());
    }
    let policy = host
        .query(ownership_contract::ask::Effective {
            program: host.seat(files_trait::NAME).await.map_err(said)?,
            key: guard.item,
        })
        .await
        .map_err(said)?
        .ok_or(say!(no_effective_resident_policy))?;
    let owner_alone = policy.owner == ownership_contract::Party::Account(account)
        && policy.write == ownership_contract::Writers::Owner
        && !policy.retired
        && policy.switched_to.is_none();
    match owner_alone {
        true => Ok(()),
        false => Err(say!(resident_requires_active_owner_only).into()),
    }
}

fn said(refusal: Error) -> String {
    view::design::sentence(&refusal)
}
