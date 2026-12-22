//! The opener key's secret: kept once model's row for this node holds it sealed to this node and it
//! is the key that row names, sealed on to each other node halo places model on and model's accounts
//! sit on that holds none for that key, and the screenshots sealed to that key opened with it.
use abi::role::halo::{FollowAsk, MAX_PAGE, QUERY, QueryAsk};
use contract::Op;
use ed25519_dalek::SigningKey;
use model::SealedOpener;
use program::{Ctx, Error, Range, wrong_state};

use crate::hosted;

pub(crate) const FOLLOWED: u32 = 3;
const SECRET: &str = "opener";

pub(crate) fn following(program: &str) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![
            model::OPENERS.prefix().as_bytes().to_vec(),
            model::ON_NODE.prefix().as_bytes().to_vec(),
        ],
    }
}

pub(crate) fn key_of(seed: &[u8; 32]) -> [u8; 32] {
    SigningKey::from_bytes(seed).verifying_key().to_bytes()
}

pub(crate) async fn seed(ctx: &Ctx) -> Result<Option<[u8; 32]>, Error> {
    let kept = hosted::secret(ctx, SECRET).await?;
    Ok(kept.and_then(|seed| seed.try_into().ok()))
}

pub(crate) fn unopened(
    me: &[u8],
    key: [u8; 32],
    on_node: &[Vec<u8>],
    given: &[(Vec<u8>, SealedOpener)],
) -> Vec<Vec<u8>> {
    let holds = |node: &Vec<u8>| given.iter().any(|(at, row)| at == node && row.key == key);
    let mut nodes: Vec<Vec<u8>> = (on_node.iter())
        .filter(|node| node.as_slice() != me && !holds(node))
        .cloned()
        .collect();
    nodes.sort();
    nodes.dedup();
    nodes
}

pub(crate) fn shot(
    seed: &[u8; 32],
    file: &[u8],
) -> Result<(abi::ProgramId, Vec<u8>, Vec<u8>), String> {
    let opened = delivery::open_as_node(seed, file).map_err(|refused| {
        format!("as the opener key does not open it ({refused}); take it again")
    })?;
    let (sealed_for, value): (abi::ProgramId, Vec<u8>) = abi::decode(&opened)
        .map_err(|fault| format!("as it holds no sealed value ({})", fault.sentence))?;
    let (bound, png) = abi::decode::<(Vec<u8>, Vec<u8>)>(&value)
        .map_err(|fault| format!("as it holds no bound shot ({})", fault.sentence))?;
    Ok((sealed_for, bound, png))
}

pub(crate) fn for_me(me: &str, sealed_for: &str, runs_as: Option<&str>) -> bool {
    sealed_for == me || runs_as == Some(me)
}

pub(crate) async fn runs_as(ctx: &Ctx, name: &str) -> Result<Option<String>, Error> {
    let asked = QueryAsk {
        program: programs_contract::PROGRAM.to_owned(),
        query: abi::encode(&programs_contract::Query::Program(name.to_owned())),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&asked)).await?;
    let programs_contract::Reply::Program { entry, .. } =
        abi::decode(&answer).map_err(program::kernel::error_from)?
    else {
        return Err(wrong_state("programs answered Program with another reply"));
    };
    Ok(entry.map(|entry| entry.program))
}

pub(crate) fn seed_of(key: [u8; 32], opened: &[u8]) -> Option<[u8; 32]> {
    let seed = opened.try_into().ok()?;
    (key_of(&seed) == key).then_some(seed)
}

async fn kept(ctx: &Ctx, row: &SealedOpener) -> Result<Option<[u8; 32]>, Error> {
    let Ok(opened) = hosted::opened(ctx, row.sealed.clone()).await else {
        return Ok(None);
    };
    let Some(seed) = seed_of(row.key, &opened) else {
        return Ok(None);
    };
    hosted::keep(ctx, SECRET, seed.to_vec()).await?;
    Ok(Some(seed))
}

async fn named(ctx: &Ctx) -> Result<Option<[u8; 32]>, Error> {
    match hosted::asked(ctx, &ctx.env().program, &model::Query::Opener).await? {
        model::Reply::Opener(named) => Ok(named),
        _ => Err(wrong_state("model answered Opener with another reply")),
    }
}

pub(crate) fn recipient(node: &[u8]) -> Option<[u8; 32]> {
    let ed25519 = node.try_into().ok()?;
    delivery::node_recipient(&ed25519).ok()
}

async fn passed(ctx: &Ctx, node: Vec<u8>, key: [u8; 32], plain: &[u8]) -> Result<(), Error> {
    let Some(recipient) = recipient(&node) else {
        return Ok(());
    };
    let sealed = hosted::sealed(ctx, recipient.to_vec(), plain.to_vec()).await?;
    let opener = Op::Opener { node, key, sealed };
    hosted::land(ctx, &opener).await.map(drop)
}

pub(crate) async fn given(ctx: &Ctx, me: &[u8]) -> Result<(), Error> {
    hosted::hold(ctx).await?;
    let openers = Range::prefix(model::OPENERS.prefix());
    let given = model::OPENERS.rows_of(ctx, &ctx.env().program, openers)?;
    let mut held = seed(ctx).await?;
    let mut ran = Vec::new();
    let mine = given.iter().find(|(at, _)| at.as_slice() == me);
    match mine {
        Some((_, row)) if held.map(|seed| key_of(&seed)) != Some(row.key) => {
            match kept(ctx, row).await {
                Ok(seed) => held = seed.or(held),
                Err(error) => ran.push(Err(error)),
            }
        }
        _ => {}
    }
    let Some(seed) = held else {
        return ran.into_iter().collect();
    };
    let key = key_of(&seed);
    let on_node: Vec<Vec<u8>> = model::ON_NODE
        .rows_of(
            ctx,
            &ctx.env().program,
            Range::prefix(model::ON_NODE.prefix()),
        )?
        .into_iter()
        .map(|(node, _)| node)
        .collect();
    let lacking = unopened(me, key, &on_node, &given);
    if lacking.is_empty() {
        return ran.into_iter().collect();
    }
    let superseded = named(ctx).await? != Some(key);
    if superseded {
        return ran.into_iter().collect();
    }
    let halo = halo_program(ctx).await?;
    let plain = abi::encode(&(ctx.env().program.clone(), seed.to_vec()));
    for node in lacking {
        match placed(ctx, &halo, &node).await {
            Ok(true) => ran.push(passed(ctx, node, key, &plain).await),
            Ok(false) => {}
            Err(error) => ran.push(Err(error)),
        }
    }
    ran.into_iter().collect()
}

async fn halo_program(ctx: &Ctx) -> Result<String, Error> {
    let roles = QueryAsk {
        program: programs_contract::PROGRAM.to_owned(),
        query: abi::encode(&programs_contract::Query::Roles),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&roles)).await?;
    let programs_contract::Reply::Roles(roles) =
        abi::decode(&answer).map_err(program::kernel::error_from)?
    else {
        return Err(wrong_state("programs answered Roles with another reply"));
    };
    let halo = roles
        .bound(abi::role::HALO)
        .map_err(program::kernel::error_from)?;
    Ok(halo.to_owned())
}

async fn placed(ctx: &Ctx, halo: &str, node: &[u8]) -> Result<bool, Error> {
    let mut after = None;
    loop {
        let asked = halo_contract::Query::Placements {
            node: node.to_vec(),
            after,
            limit: Some(MAX_PAGE),
        };
        let asked = QueryAsk {
            program: halo.to_owned(),
            query: abi::encode(&asked),
        };
        let answer = ctx.call_raw(QUERY, abi::encode(&asked)).await?;
        let halo_contract::Reply::Placements {
            placements, next, ..
        } = abi::decode(&answer).map_err(program::kernel::error_from)?
        else {
            return Err(wrong_state("halo answered Placements with another reply"));
        };
        if (placements.iter()).any(|placement| placement.program == ctx.env().program) {
            return Ok(true);
        }
        match next {
            Some(next) => after = Some(next),
            None => return Ok(false),
        }
    }
}
