//! The repositories the pack seeds a new network's forge with (task 1186): each one's single
//! shallow commit pushed from its pack file to its ref, from what seed/seed.toml names.

use abi::founding::Blob;
use identity_contract::PageRequest;

use super::call;
use crate::port::{Port, Refused};

const SEED: &str = "seed/seed.toml";
const FORGE: &str = "forge";
const BLOBS: &str = "blobs";
const PAGE: u64 = 100;

/// One repository a founded forge starts with, as seed.toml names it.
pub struct Seed {
    pub repo: String,
    commit: String,
    name: String,
    pack: String,
}

fn seeds(text: &str) -> Result<Vec<Seed>, Refused> {
    let table: toml::Table = text
        .parse()
        .map_err(|error| format!("The pack's {SEED} does not read: {error}"))?;
    let rows = table.get("seed").and_then(toml::Value::as_array);
    let word = |row: &toml::Table, key: &str| -> Result<String, Refused> {
        let word = row.get(key).and_then(toml::Value::as_str);
        word.map(str::to_owned)
            .ok_or_else(|| format!("A seed in the pack's {SEED} names no {key}."))
    };
    let mut seeds = Vec::new();
    for row in rows.into_iter().flatten().filter_map(toml::Value::as_table) {
        seeds.push(Seed {
            repo: word(row, "repo")?,
            commit: word(row, "commit")?,
            name: word(row, "ref")?,
            pack: word(row, "pack")?,
        });
    }
    Ok(seeds)
}

pub async fn listed(port: &impl Port) -> Result<Vec<Seed>, Refused> {
    let Some(bytes) = call::read(port, SEED).await? else {
        return Ok(Vec::new());
    };
    let text = String::from_utf8(bytes).map_err(|_| format!("The pack's {SEED} is not UTF-8."))?;
    seeds(&text)
}

async fn at(port: &impl Port, repo: &str, name: &str) -> Result<Option<String>, Refused> {
    let mut after = None;
    loop {
        let page = PageRequest {
            after,
            limit: Some(PAGE),
        };
        let asked = forge::ask::Refs {
            repo: repo.to_owned(),
            page,
        };
        let (_, refs) = call::asked(port, FORGE, asked).await?;
        if let Some(held) = refs.items.iter().find(|held| held.name == name.as_bytes()) {
            return Ok(Some(held.target.clone()));
        }
        match refs.next {
            Some(next) => after = Some(next),
            None => return Ok(None),
        }
    }
}

pub fn request_of(commit: &str, name: &str) -> Vec<u8> {
    let zero = "0".repeat(commit.len());
    let mut request = Vec::new();
    let shallow = format!("shallow {commit}");
    gitcore::wire::pktline::push(&mut request, shallow.as_bytes());
    let command = format!("{zero} {commit} {name}\0report-status");
    gitcore::wire::pktline::push(&mut request, command.as_bytes());
    request.extend_from_slice(gitcore::wire::pktline::flush());
    request
}

async fn created(port: &impl Port, seed: &Seed) -> Result<(), Refused> {
    let hash = match seed.commit.len() {
        64 => abi::HashKind::Sha256,
        _ => abi::HashKind::Sha1,
    };
    let create = forge::Op::Create {
        repo: seed.repo.clone(),
        hash,
    };
    match call::sent(port, FORGE, &create).await {
        Err(refusal) if refusal.reason != abi::reason::ALREADY_EXISTS => Err(refusal.sentence),
        _ => Ok(()),
    }
}

async fn pushed(port: &impl Port, seed: &Seed) -> Result<(), Refused> {
    created(port, seed).await?;
    if at(port, &seed.repo, &seed.name).await?.as_deref() == Some(seed.commit.as_str()) {
        return Ok(());
    }
    let packed = vec![Blob::Pack(format!("seed/{}", seed.pack))];
    let ids = call::put(port, forge::PACK_KIND, packed).await?;
    let push = forge::Op::Push {
        repo: seed.repo.clone(),
        request: request_of(&seed.commit, &seed.name),
        pack: ids.first().cloned(),
    };
    let report = call::send(port, FORGE, &push).await?;
    call::send(port, BLOBS, &blob::contract::Op::Taken { blobs: ids }).await?;
    match at(port, &seed.repo, &seed.name).await?.as_deref() == Some(seed.commit.as_str()) {
        true => Ok(()),
        false => Err(format!(
            "forge did not move {} of {} to {}: {}",
            seed.name,
            seed.repo,
            seed.commit,
            String::from_utf8_lossy(&report)
        )),
    }
}

pub async fn seed(port: &impl Port, seeds: &[Seed]) -> Result<(), Refused> {
    for seed in seeds {
        pushed(port, seed).await?;
    }
    Ok(())
}
