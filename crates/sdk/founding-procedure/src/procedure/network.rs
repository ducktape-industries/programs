//! After genesis, on the network: the founder's account, the validator vote its node holds for it,
//! every halo code the network approves held, and the halo programs placed on the node, which the
//! founder lets the network place on and allows the grants they need.

use crosspond_contract as crosspond;
use halo_contract as halo;
use identity_contract::{self as identity, PageRequest};
use valset_contract as valset;

use super::call;
use crate::port::{Port, Refused};

pub const IDENTITY: &str = identity::PROGRAM;
const VALSET: &str = valset::PROGRAM;
pub const HALO: &str = halo::PROGRAM;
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

pub async fn vote(
    port: &impl Port,
    founder: &[u8],
    account: u64,
    node: &[u8],
) -> Result<(), Refused> {
    let voices = valset::ask::Voices {
        key: founder.to_vec(),
    };
    if !call::asked(port, VALSET, voices).await?.is_empty() {
        return Ok(());
    }
    let voter = agent(port, account, VOTER).await?;
    join_key(port, voter, node).await
}

async fn join_key(port: &impl Port, account: u64, key: &[u8]) -> Result<(), Refused> {
    let of_key = identity::ask::OfKey { key: key.to_vec() };
    if call::asked(port, IDENTITY, of_key).await?.is_some() {
        return Ok(());
    }
    let generation = identity::ask::Generation { key: key.to_vec() };
    let generation = call::asked(port, IDENTITY, generation).await?;
    let consented = call::node_consent(port, account, generation, u64::MAX).await?;
    let add = identity::Op::AddKey {
        scheme: abi::Scheme::Ed25519,
        label: Some(NODE_KEY.to_owned()),
        consent: identity::Consent {
            key: consented.key,
            account,
            expires_at: u64::MAX,
            proof: consented.proof,
        },
    };
    call::send(port, IDENTITY, &add).await.map(drop)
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

pub async fn created(port: &impl Port, name: &str) -> Result<u64, Refused> {
    let create = identity::Op::CreateAgent {
        name: name.to_owned(),
    };
    call::made(port, IDENTITY, &create).await
}

async fn agent(port: &impl Port, manager: u64, name: &str) -> Result<u64, Refused> {
    match named(&managed(port, manager).await?, name) {
        Some(account) => Ok(account),
        None => created(port, name).await,
    }
}

pub async fn place(port: &impl Port, node: &[u8], program: &str) -> Result<(), Refused> {
    let listed = halo::ask::Node { key: node.to_vec() };
    let Some(listed) = call::asked(port, HALO, listed).await? else {
        return Err("This node is not listed on the network.".to_owned());
    };
    if listed.owner.is_none() {
        let claim = halo::Op::Claim {
            node: node.to_vec(),
        };
        call::send(port, HALO, &claim).await?;
    }
    if placed(port, node, program).await?.is_some() {
        return Ok(());
    }
    hosted(port, node, program).await?;
    let place = halo::Op::PlaceOn {
        node: node.to_vec(),
        program: program.to_owned(),
        folder: None,
    };
    let motion = valset::Motion::Role {
        role: abi::role::HALO.to_owned(),
        op: abi::encode(&place),
    };
    match call::made(port, VALSET, &valset::Op::Vote(motion)).await? {
        valset::Voted::Counted { votes, needed } => Err(format!(
            "Your vote to place {program} on this node is counted, {votes} of the {needed} it needs: it is placed once the other validators vote for it."
        )),
        valset::Voted::Enacted => match placed(port, node, program).await? {
            Some(_) => Ok(()),
            None => Err(format!(
                "The validators' vote passed, but halo refused to place {program} on this node."
            )),
        },
    }
}

pub async fn linked(port: &impl Port, node: &[u8]) -> Result<(), Refused> {
    place(port, node, crosspond::PROGRAM).await?;
    let listed: crosspond::Reply =
        call::query(port, crosspond::PROGRAM, &crosspond::Query::Halos).await?;
    let crosspond::Reply::Halos(listed) = listed else {
        return Err("crosspond answered another question than its halos".to_owned());
    };
    if listed.iter().any(|relay| relay.key == node) {
        return Ok(());
    }
    let mut halos = listed;
    halos.push(crosspond::Relay {
        key: node.to_vec(),
        at: String::new(),
    });
    halos.sort_by(|one, other| one.key.cmp(&other.key));
    let named = crosspond::Op::Halos { halos };
    configure_link(port, named).await
}

pub async fn introduce(port: &impl Port, asker: u64, signer: u64) -> Result<(), Refused> {
    let Some((network, origin)) = super::pack::INTRODUCTION else {
        return Ok(());
    };
    if !super::runs(port, "ducktape-industries/approvals").await? {
        return Ok(());
    }
    let current: crosspond::Reply =
        call::query(port, crosspond::PROGRAM, &crosspond::Query::Introduction).await?;
    match current {
        crosspond::Reply::Introduction(Some(_)) => return Ok(()),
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
        return Ok(());
    }
    let invitation = crosspond::Invitation {
        network,
        origin: origin.to_owned(),
        asker,
        signer,
    };
    configure_link(port, crosspond::Op::Introduce { invitation }).await
}

async fn configure_link(port: &impl Port, op: crosspond::Op) -> Result<(), Refused> {
    let motion = valset::Motion::Role {
        role: abi::role::CROSSPOND.to_owned(),
        op: abi::encode(&op),
    };
    match call::made(port, VALSET, &valset::Op::Vote(motion)).await? {
        valset::Voted::Counted { votes, needed } => Err(format!(
            "Your vote to configure outgoing links is counted, {votes} of the {needed} it needs: it holds once the other validators vote for it."
        )),
        valset::Voted::Enacted => Ok(()),
    }
}

async fn hosted(port: &impl Port, node: &[u8], program: &str) -> Result<(), Refused> {
    let asked = halo::ask::Hosting { key: node.to_vec() };
    let Some(hosting) = call::asked(port, HALO, asked).await? else {
        return Err("This node is not listed on the network.".to_owned());
    };
    let row = halo::ask::Grants {
        program: program.to_owned(),
    };
    let needs = call::asked(port, HALO, row)
        .await?
        .unwrap_or_default()
        .grants;
    let unallowed: Vec<halo::Capability> = (needs.iter())
        .filter(|grant| !hosting.allowed.contains(grant))
        .copied()
        .collect();
    if !unallowed.is_empty() {
        let mut grants = hosting.allowed;
        grants.extend(unallowed);
        let allow = halo::Op::Allow {
            node: node.to_vec(),
            grants,
        };
        call::send(port, HALO, &allow).await?;
    }
    if !hosting.chain_places {
        let attach = halo::Op::Attach {
            node: node.to_vec(),
            attached: true,
        };
        call::send(port, HALO, &attach).await?;
    }
    Ok(())
}

pub async fn placed(
    port: &impl Port,
    node: &[u8],
    program: &str,
) -> Result<Option<halo::PlacementId>, Refused> {
    let mut after = None;
    loop {
        let asked = halo::ask::Placements {
            node: node.to_vec(),
            after,
            limit: Some(halo::MAX_PAGE),
        };
        let (_, placements, next) = call::asked(port, HALO, asked).await?;
        let same = |placement: &halo::Placement| placement.program == program;
        if let Some(placement) = placements.iter().find(|placement| same(placement)) {
            return Ok(Some(placement.id));
        }
        match next {
            Some(next) => after = Some(next),
            None => return Ok(None),
        }
    }
}
