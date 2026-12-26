//! After genesis, on the network: the founder's account, the validator vote its node holds for it,
//! the web app the network serves, and the halo programs placed on the node, which the founder lets
//! the network place on and allows the grants they need.

use abi::founding::Blob;
use crosspond_contract as crosspond;
use halo_contract as halo;
use identity_contract::{self as identity, PageRequest};
use valset_contract::{self as valset, web};

use super::call::{self, Batch};
use super::{Runs, SECRETS, catalog, owners};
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
    call::asked(port, IDENTITY, of_key).await?.ok_or_else(|| {
        port.tongue().say(
            "identity founded no account for this device's key",
            "이 기기의 키로 만들어진 계정이 없습니다",
        )
    })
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
    founder: u64,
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
        (runs.secrets, SECRETS),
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
    if runs.ownership {
        votes.extend(owners::name(port, founder, &mut batch).await?);
    }
    if let Some(code) = runs.catalog {
        catalog::connect(port, node, code, &mut batch).await?;
    }
    let outputs = batch.send(port).await?;
    writes(port, node).await?;
    passed(port, &outputs, votes).await
}

async fn writes(port: &impl Port, node: &[u8]) -> Result<(), Refused> {
    let asked = halo::ask::Writes { key: node.to_vec() };
    match call::asked(port, HALO, asked).await?.and_then(|it| it.why) {
        Some(why) => Err(port.tongue().say(
            format!("This node is yours now, but it cannot write to the network: {why}"),
            format!("이 노드는 이제 내 것이지만, 네트워크에 쓰지 못합니다: {why}"),
        )),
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
    let outputs = batch.send(port).await?;
    writes(port, node).await?;
    passed(port, &outputs, votes).await?;
    placed(port, node, program).await?.ok_or_else(|| {
        port.tongue().say(
            format!("halo lists no placement of {program} on this node."),
            format!("halo 프로그램에 이 노드의 {program} 배치가 없습니다."),
        )
    })
}

pub struct Vote {
    step: usize,
    about: String,
    motion: Moved,
}

enum Moved {
    Known(valset::Motion),
    Naming {
        made: usize,
        motion: fn(u64) -> valset::Motion,
    },
}

pub fn cast(step: usize, about: String, motion: valset::Motion) -> Vote {
    let motion = Moved::Known(motion);
    Vote {
        step,
        about,
        motion,
    }
}

fn answered<T: borsh::BorshDeserialize>(
    port: &impl Port,
    outputs: &[Vec<u8>],
    step: usize,
) -> Result<T, Refused> {
    let output = outputs.get(step).ok_or_else(|| {
        port.tongue()
            .say("a step answered nothing", "보낸 작업 하나에 답이 없습니다")
    })?;
    abi::decode(output).map_err(|refusal| {
        port.tongue()
            .fault("보낸 작업의 답을 읽지 못했습니다", refusal.sentence)
    })
}

pub async fn passed(
    port: &impl Port,
    outputs: &[Vec<u8>],
    votes: impl IntoIterator<Item = Vote>,
) -> Result<(), Refused> {
    let tongue = port.tongue();
    for Vote {
        step,
        about,
        motion,
    } in votes
    {
        if let valset::Voted::Counted { votes, needed } = answered(port, outputs, step)? {
            return Err(tongue.say(
                format!(
                    "Your vote to {about} is counted, {votes} of the {needed} it needs: it holds once the other validators vote for it."
                ),
                format!(
                    "'{about}' 투표에 내 표를 냈습니다. 필요한 {needed}표 가운데 {votes}표가 모였고, 다른 검증자도 찬성해야 통과됩니다."
                ),
            ));
        }
        let motion = match motion {
            Moved::Known(motion) => motion,
            Moved::Naming { made, motion } => motion(answered(port, outputs, made)?),
        };
        let its_effect_is_valsets_own = !matches!(motion, valset::Motion::Role { .. });
        if its_effect_is_valsets_own {
            continue;
        }
        let decision = call::asked(port, VALSET, valset::ask::Decision { motion }).await?;
        match decision.map(|decision| decision.outcome) {
            Some(valset::Outcome::Applied) => {}
            Some(valset::Outcome::Refused { why, .. }) => {
                return Err(tongue.say(
                    format!("The validators' vote to {about} passed, but it was refused: {why}"),
                    format!("'{about}' 투표는 통과됐지만 받아들여지지 않았습니다: {why}"),
                ));
            }
            Some(valset::Outcome::Sent | valset::Outcome::Each(_)) | None => {
                return Err(tongue.say(
                    format!(
                        "The validators' vote to {about} passed, but it has not been answered yet."
                    ),
                    format!("'{about}' 투표는 통과됐지만 아직 답이 오지 않았습니다."),
                ));
            }
        }
    }
    Ok(())
}

pub fn moved<O: borsh::BorshSerialize>(role: &str, op: &O) -> valset::Motion {
    valset::Motion::Role {
        role: role.to_owned(),
        op: abi::encode(op),
    }
}

fn voted<O: borsh::BorshSerialize>(batch: &mut Batch, role: &str, op: &O, about: String) -> Vote {
    let motion = moved(role, op);
    let step = batch.add(VALSET, &valset::Op::Vote(motion.clone()));
    cast(step, about, motion)
}

pub fn voted_naming(
    batch: &mut Batch,
    made: usize,
    motion: fn(u64) -> valset::Motion,
    about: String,
) -> Vote {
    let step = batch.add_naming(made, VALSET, |made| valset::Op::Vote(motion(made)));
    let motion = Moved::Naming { made, motion };
    Vote {
        step,
        about,
        motion,
    }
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
        return Err(port.tongue().say(
            "The node put another number of blobs than the pack's one web app.",
            "팩의 웹 앱은 하나인데 노드가 다른 개수를 올렸습니다.",
        ));
    };
    let motion = valset::Motion::Web { archive };
    let step = batch.add(VALSET, &valset::Op::Vote(motion.clone()));
    let taken = blob::contract::Op::Taken {
        blobs: vec![archive],
    };
    batch.add(BLOBS, &taken);
    let about = port
        .tongue()
        .say("serve the pack's web app", "팩의 웹 앱 올리기");
    Ok(Some(cast(step, about, motion)))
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
        return Err(port.tongue().say(
            "This node is not listed on the network.",
            "이 노드가 네트워크의 노드 목록에 없습니다.",
        ));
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
        let about = port.tongue().say(
            format!("place {program} on this node"),
            format!("이 노드에 {program} 두기"),
        );
        voted(batch, abi::role::HALO, &place, about)
    });
    Ok(votes.collect())
}

async fn link(port: &impl Port, node: &[u8], batch: &mut Batch) -> Result<Option<Vote>, Refused> {
    let listed: crosspond::Reply =
        call::query(port, crosspond::PROGRAM, &crosspond::Query::Halos).await?;
    let crosspond::Reply::Halos(mut halos) = listed else {
        return Err(port.tongue().say(
            "crosspond answered another question than its halos",
            "crosspond 프로그램이 묻지 않은 것에 답했습니다",
        ));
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
    let about = port
        .tongue()
        .say("configure outgoing links", "바깥 네트워크와 잇기");
    Ok(Some(voted(batch, abi::role::CROSSPOND, &named, about)))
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
