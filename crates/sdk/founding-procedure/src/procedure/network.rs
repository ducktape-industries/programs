//! After genesis, on the network: the founder's account, the validator vote its node holds for it,
//! the web app the network serves, and the halo programs placed on the node, which the founder lets
//! the network place on and allows the grants they need.

use abi::founding::Blob;
use crosspond_contract as crosspond;
use halo_contract as halo;
use identity_contract::{self as identity, PageRequest};
use valset_contract::{self as valset, web};

use super::call::{self, Batch};
use super::{Runs, catalog};
use crate::port::{Port, Refused};

pub const IDENTITY: &str = identity::PROGRAM;
const VALSET: &str = valset::PROGRAM;
pub const HALO: &str = halo::PROGRAM;
const BLOBS: &str = "blobs";
const VOTER: &str = "validator";
const NODE_KEY: &str = "node";
const PAGE: u64 = 100;

pub async fn account(port: &impl Port, founder: &[u8]) -> Result<u64, Refused> {
    let of_key = identity::ask::OfKey {
        key: founder.to_vec(),
    };
    call::asked(port, IDENTITY, of_key)
        .await?
        .ok_or_else(|| "identity founded no account for this device's key".to_owned())
}

pub async fn voter(
    port: &impl Port,
    founder: &[u8],
    account: u64,
    node: &[u8],
) -> Result<Option<identity::Op>, Refused> {
    let voices = valset::ask::Voices {
        key: founder.to_vec(),
    };
    if !call::asked(port, VALSET, voices).await?.is_empty() {
        return Ok(None);
    }
    let voter = agent(port, account, VOTER).await?;
    let of_key = identity::ask::OfKey { key: node.to_vec() };
    if call::asked(port, IDENTITY, of_key).await?.is_some() {
        return Ok(None);
    }
    let generation = identity::ask::Generation { key: node.to_vec() };
    let generation = call::asked(port, IDENTITY, generation).await?;
    let consented = call::node_consent(port, voter, generation, u64::MAX).await?;
    Ok(Some(identity::Op::AddKey {
        scheme: abi::Scheme::Ed25519,
        label: Some(NODE_KEY.to_owned()),
        consent: identity::Consent {
            key: consented.key,
            account: voter,
            expires_at: u64::MAX,
            proof: consented.proof,
        },
    }))
}

pub async fn managed(port: &impl Port, by: u64) -> Result<Vec<(String, u64)>, Refused> {
    let mut held = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest {
            after,
            limit: Some(PAGE),
        };
        let asked = identity::ask::Managed { by, page };
        let accounts = call::asked(port, IDENTITY, asked).await?;
        let live = accounts
            .items
            .into_iter()
            .filter(|account| !account.revoked());
        held.extend(live.map(|account| (account.card.name, account.number)));
        match accounts.next {
            Some(next) => after = Some(next),
            None => return Ok(held),
        }
    }
}

pub fn named(agents: &[(String, u64)], name: &str) -> Option<u64> {
    (agents.iter())
        .find(|(held, _)| held == name)
        .map(|(_, account)| *account)
}

pub fn create(name: &str) -> identity::Op {
    identity::Op::CreateAgent {
        name: name.to_owned(),
    }
}

async fn agent(port: &impl Port, manager: u64, name: &str) -> Result<u64, Refused> {
    match named(&managed(port, manager).await?, name) {
        Some(account) => Ok(account),
        None => call::made(port, IDENTITY, &create(name)).await,
    }
}

pub async fn start(
    port: &impl Port,
    node: &[u8],
    voter: Option<identity::Op>,
    runs: &Runs,
) -> Result<(), Refused> {
    let mut batch = Batch::default();
    if let Some(key) = voter {
        batch.add(IDENTITY, &key);
    }
    let hosted: Vec<&str> = [
        (runs.model, model_contract::PROGRAM),
        (runs.crosspond, crosspond::PROGRAM),
        (runs.catalog.is_some(), egress_contract::PROGRAM),
    ]
    .into_iter()
    .filter_map(|(runs, program)| runs.then_some(program))
    .collect();
    let mut votes = place(port, node, &hosted, &mut batch).await?;
    votes.extend(serve(port, &mut batch).await?);
    if runs.crosspond {
        votes.extend(link(port, node, &mut batch).await?);
    }
    if let Some(code) = runs.catalog {
        catalog::connect(port, node, code, &mut batch).await?;
    }
    let outputs = batch.send(port).await?;
    counted(&outputs, &votes)?;
    let held = placements(port, node).await?;
    match hosted.iter().find(|program| on(&held, program).is_none()) {
        Some(program) => Err(refused(program)),
        None => Ok(()),
    }
}

pub async fn host(
    port: &impl Port,
    node: &[u8],
    program: &str,
) -> Result<halo::PlacementId, Refused> {
    let mut batch = Batch::default();
    let votes = place(port, node, &[program], &mut batch).await?;
    counted(&batch.send(port).await?, &votes)?;
    placed(port, node, program)
        .await?
        .ok_or_else(|| refused(program))
}

fn refused(program: &str) -> Refused {
    format!("The validators' vote passed, but halo refused to place {program} on this node.")
}

pub struct Vote {
    step: usize,
    about: String,
}

pub fn counted(outputs: &[Vec<u8>], votes: &[Vote]) -> Result<(), Refused> {
    for Vote { step, about } in votes {
        let output = outputs.get(*step).ok_or("a vote answered nothing")?;
        let voted = abi::decode(output).map_err(|refusal| refusal.sentence)?;
        if let valset::Voted::Counted { votes, needed } = voted {
            return Err(format!(
                "Your vote to {about} is counted, {votes} of the {needed} it needs: it holds once the other validators vote for it."
            ));
        }
    }
    Ok(())
}

fn voted<O: borsh::BorshSerialize>(batch: &mut Batch, role: &str, op: &O, about: String) -> Vote {
    let motion = valset::Motion::Role {
        role: role.to_owned(),
        op: abi::encode(op),
    };
    let step = batch.add(VALSET, &valset::Op::Vote(motion));
    Vote { step, about }
}

async fn serve(port: &impl Port, batch: &mut Batch) -> Result<Option<Vote>, Refused> {
    if call::asked(port, VALSET, valset::ask::Web).await?.is_some() {
        return Ok(None);
    }
    if !call::packed(port, web::FILE).await? {
        return Ok(None);
    }
    let packed = vec![Blob::Pack(web::FILE.to_owned())];
    let put = call::put(port, web::KIND, packed).await?;
    let [archive] = put[..] else {
        return Err("The node put another number of blobs than the pack's one web app.".to_owned());
    };
    let up = valset::Op::Vote(valset::Motion::Web { archive });
    let step = batch.add(VALSET, &up);
    let taken = blob::contract::Op::Taken {
        blobs: vec![archive],
    };
    batch.add(BLOBS, &taken);
    let about = "serve the pack's web app".to_owned();
    Ok(Some(Vote { step, about }))
}

async fn place(
    port: &impl Port,
    node: &[u8],
    programs: &[&str],
    batch: &mut Batch,
) -> Result<Vec<Vote>, Refused> {
    let held = placements(port, node).await?;
    let unplaced: Vec<&str> = (programs.iter().copied())
        .filter(|program| on(&held, program).is_none())
        .collect();
    if unplaced.is_empty() {
        return Ok(Vec::new());
    }
    let asked = halo::ask::Hosting { key: node.to_vec() };
    let Some(hosting) = call::asked(port, HALO, asked).await? else {
        return Err("This node is not listed on the network.".to_owned());
    };
    if hosting.node.owner.is_none() {
        let claim = halo::Op::Claim {
            node: node.to_vec(),
        };
        batch.add(HALO, &claim);
    }
    let mut grants = hosting.allowed.clone();
    for program in &unplaced {
        let row = halo::ask::Grants {
            program: (*program).to_owned(),
        };
        let needs = call::asked(port, HALO, row).await?.unwrap_or_default();
        for grant in needs.grants {
            if !grants.contains(&grant) {
                grants.push(grant);
            }
        }
    }
    if grants != hosting.allowed {
        let allow = halo::Op::Allow {
            node: node.to_vec(),
            grants,
        };
        batch.add(HALO, &allow);
    }
    if !hosting.chain_places {
        let attach = halo::Op::Attach {
            node: node.to_vec(),
            attached: true,
        };
        batch.add(HALO, &attach);
    }
    let votes = unplaced.into_iter().map(|program| {
        let place = halo::Op::PlaceOn {
            node: node.to_vec(),
            program: program.to_owned(),
            folder: None,
        };
        let about = format!("place {program} on this node");
        voted(batch, abi::role::HALO, &place, about)
    });
    Ok(votes.collect())
}

async fn link(port: &impl Port, node: &[u8], batch: &mut Batch) -> Result<Option<Vote>, Refused> {
    let listed: crosspond::Reply =
        call::query(port, crosspond::PROGRAM, &crosspond::Query::Halos).await?;
    let crosspond::Reply::Halos(mut halos) = listed else {
        return Err("crosspond answered another question than its halos".to_owned());
    };
    if halos.iter().any(|relay| relay.key == node) {
        return Ok(None);
    }
    halos.push(crosspond::Relay {
        key: node.to_vec(),
        at: String::new(),
    });
    halos.sort_by(|one, other| one.key.cmp(&other.key));
    let named = crosspond::Op::Halos { halos };
    Ok(Some(configure_link(batch, &named)))
}

pub async fn introduce(
    port: &impl Port,
    (network, origin): ([u8; 32], &str),
    asker: u64,
    signer: u64,
    batch: &mut Batch,
) -> Result<Option<Vote>, Refused> {
    if super::entry(port, "ducktape-industries/approvals")
        .await?
        .is_none()
    {
        return Ok(None);
    }
    let current: crosspond::Reply =
        call::query(port, crosspond::PROGRAM, &crosspond::Query::Introduction).await?;
    match current {
        crosspond::Reply::Introduction(Some(_)) => return Ok(None),
        crosspond::Reply::Introduction(None) => {}
        _ => return Err("crosspond did not answer Introduction".to_owned()),
    }
    let to = crosspond::Query::To {
        network,
        after: None,
        limit: Some(1),
    };
    let prior: crosspond::Reply = call::query(port, crosspond::PROGRAM, &to).await?;
    let crosspond::Reply::Linked { links, .. } = prior else {
        return Err("crosspond did not answer To".to_owned());
    };
    if !links.is_empty() {
        return Ok(None);
    }
    let invitation = crosspond::Invitation {
        network,
        origin: origin.to_owned(),
        asker,
        signer,
    };
    let introduce = crosspond::Op::Introduce { invitation };
    Ok(Some(configure_link(batch, &introduce)))
}

fn configure_link(batch: &mut Batch, op: &crosspond::Op) -> Vote {
    let about = "configure outgoing links".to_owned();
    voted(batch, abi::role::CROSSPOND, op, about)
}

pub async fn placed(
    port: &impl Port,
    node: &[u8],
    program: &str,
) -> Result<Option<halo::PlacementId>, Refused> {
    Ok(on(&placements(port, node).await?, program))
}

async fn placements(port: &impl Port, node: &[u8]) -> Result<Vec<halo::Placement>, Refused> {
    let (mut held, mut after) = (Vec::new(), None);
    loop {
        let asked = halo::ask::Placements {
            node: node.to_vec(),
            after,
            limit: Some(halo::MAX_PAGE),
        };
        let (_, placements, next) = call::asked(port, HALO, asked).await?;
        held.extend(placements);
        match next {
            Some(next) => after = Some(next),
            None => return Ok(held),
        }
    }
}

fn on(held: &[halo::Placement], program: &str) -> Option<halo::PlacementId> {
    let placement = held.iter().find(|placement| placement.program == program);
    placement.map(|placement| placement.id)
}
