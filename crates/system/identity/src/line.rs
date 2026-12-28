//! The line that adds a computer, made whole by the network for whoever sends one op: the secret of
//! its invite, which everyone can read here, and how a computer finds the network. It is the open text
//! of core's `node_seal::reach`, under no node's signature, since a program has no node's key.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, unexpected_reply, wrong_state};
use abi::open::Open;
use abi::role;
use abi::role::halo::Coordinators;
use borsh::BorshSerialize;
use ed25519_dalek::SigningKey;
use store::Item;

use crate::{ComputerInvite, JOIN};

pub(crate) const LINES_MADE: Item<u64> = Item::new("lines-made");
const SECRET: &[u8] = b"ducktape:identity:line";
const LINK: &str = "duck://#";
const LETTERS: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

type Key = [u8; 32];

#[derive(BorshSerialize)]
struct Text {
    told: Vec<u8>,
    signature: Vec<u8>,
    invite: Option<Key>,
}

/// Any of the members lets the computer in: `node` first, then `others`.
#[derive(BorshSerialize)]
struct Told {
    node: Key,
    chain: String,
    coordinators: Vec<Open<Listed>>,
    sequence: u64,
    others: Vec<Key>,
}

#[derive(BorshSerialize)]
struct Listed {
    key: Key,
    ways: Vec<Open<Way>>,
}

#[derive(BorshSerialize)]
enum Way {
    Halo(String),
}

pub(crate) fn made(ctx: &ExecCtx, maker: AccountNumber) -> Result<ComputerInvite, Error> {
    let secret = secret(ctx, maker)?;
    let chain = String::from_utf8_lossy(&ctx.env().chain_id).into_owned();
    let text = text(chain, members(ctx)?, coordinators(ctx)?, secret)?;
    let key = SigningKey::from_bytes(&secret).verifying_key();
    Ok(ComputerInvite {
        key: key.to_bytes().to_vec(),
        join: JOIN.to_owned(),
        line: Some(format!("{JOIN} '{text}'")),
    })
}

fn secret(ctx: &ExecCtx, maker: AccountNumber) -> Result<Key, Error> {
    let made = LINES_MADE.get(ctx)?.unwrap_or_default();
    LINES_MADE.put(ctx, &(made + 1));
    let env = ctx.env();
    let drawn = [
        SECRET,
        &env.chain_id,
        &maker.to_le_bytes(),
        &env.height.to_le_bytes(),
        &made.to_le_bytes(),
    ];
    Ok(ctx.sha256(drawn.concat()))
}

fn members(ctx: &QueryCtx) -> Result<Vec<Key>, Error> {
    let env = ctx.env();
    let validators = env.role(role::VALIDATORS)?;
    match ctx.query(validators, &valset_contract::Query::Validators)? {
        valset_contract::Reply::Validators(seated) => Ok(keys(seated)),
        other => Err(unexpected_reply(validators, "Validators", &other)),
    }
}

fn coordinators(ctx: &QueryCtx) -> Result<Coordinators, Error> {
    let env = ctx.env();
    let halo = env.role(role::HALO)?;
    match ctx.query(halo, &halo_contract::Query::Coordinators)? {
        halo_contract::Reply::Coordinators(listed) => Ok(listed),
        other => Err(unexpected_reply(halo, "Coordinators", &other)),
    }
}

fn keys(listed: Vec<Vec<u8>>) -> Vec<Key> {
    let keys = listed.into_iter().filter_map(|key| key.try_into().ok());
    keys.collect()
}

fn text(
    chain: String,
    members: Vec<Key>,
    listed: Coordinators,
    secret: Key,
) -> Result<String, Error> {
    let mut members = members.into_iter();
    let node = members
        .next()
        .ok_or_else(|| wrong_state("no validator is seated to let a computer in"))?;
    let coordinators: Vec<Open<Listed>> = (listed.list.into_iter())
        .filter_map(|coordinator| {
            Some(Open::of(&Listed {
                key: coordinator.key.try_into().ok()?,
                ways: vec![Open::of(&Way::Halo(coordinator.at))],
            }))
        })
        .collect();
    if coordinators.is_empty() {
        return Err(wrong_state(
            "this network names no coordinator, so no line leads a computer to it from elsewhere: the validators' vote names one (halo's ChangeCoordinators)",
        ));
    }
    let told = Told {
        node,
        chain,
        coordinators,
        sequence: listed.sequence,
        others: members.collect(),
    };
    let text = Text {
        told: abi::encode(&told),
        signature: Vec::new(),
        invite: Some(secret),
    };
    Ok(format!("{LINK}{}", letters(&abi::encode(&text))))
}

fn letters(bytes: &[u8]) -> String {
    let mut letters = String::new();
    let (mut held, mut bits) = (0u32, 0u32);
    for byte in bytes {
        held = (held << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            letters.push(char::from(LETTERS[((held >> bits) & 31) as usize]));
        }
        held &= (1 << bits) - 1;
    }
    if bits > 0 {
        letters.push(char::from(LETTERS[((held << (5 - bits)) & 31) as usize]));
    }
    letters
}

#[cfg(test)]
mod tests;
