//! The line that adds a computer: the command each begins with, which runs the script of whoever publishes
//! the Ducktape used here (`profile_trait::publisher`) and names the validators at a web address, and, for
//! whoever sends one op, what follows it with the invite's secret, which everyone can read here: the
//! network's own link (`ducklink::NetworkLink`), or, until a validator says that the link finds the
//! network, the text of core's `node_seal::reach`, unsigned, since a program has no node's key.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, unexpected_reply, wrong_state};
use abi::carrier::valset::FOUND_BY_LINK;
use abi::open::Open;
use abi::protocol::Founding;
use abi::role;
use abi::role::halo::{Coordinator, Coordinators};
use borsh::BorshSerialize;
use ducklink::{Brings, ChainId, Lets, NetworkLink};
use ed25519_dalek::SigningKey;
use light::Trust;
use profile_trait::{Publisher, publisher};
use store::Item;

use crate::ComputerInvite;

pub(crate) const LINES_MADE: Item<u64> = Item::new("lines-made");
const SECRET: &[u8] = b"ducktape:identity:line";
const LINK: &str = "duck://#";
const THROUGH: &str = "--through=";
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

/// A validator, which lets a computer in, and the address it registered where that is a web address.
struct Seated {
    key: Key,
    web: Option<String>,
}

pub(crate) fn by_a_secret_of_its_makers(
    ctx: &QueryCtx,
    key: Vec<u8>,
) -> Result<ComputerInvite, Error> {
    Ok(ComputerInvite {
        key,
        join: command(&publisher(ctx)?, &seated(ctx)?),
        line: None,
    })
}

pub(crate) fn made(ctx: &ExecCtx, maker: AccountNumber) -> Result<ComputerInvite, Error> {
    let chain = String::from_utf8_lossy(&ctx.env().chain_id).into_owned();
    let seated = seated(ctx)?;
    let listed = coordinators(ctx)?;
    let join = command(&publisher(ctx)?, &seated);
    let secret = secret(ctx, maker)?;
    let text = match link(ctx, &chain, &listed.list, secret)? {
        Some(link) => link.to_string(),
        None => text(chain, seated, listed, secret)?,
    };
    let key = SigningKey::from_bytes(&secret).verifying_key();
    Ok(ComputerInvite {
        key: key.to_bytes().to_vec(),
        line: Some(format!("{join} '{text}'")),
        join,
    })
}

fn command(publisher: &Publisher, seated: &[Seated]) -> String {
    let run = format!("curl -fsSL {} | sh -s --", publisher.join_script());
    let at_the_web = seated.iter().filter_map(|Seated { key, web }| {
        let web = web.as_deref()?;
        Some(format!("{}@{web}", abi::hex(key)))
    });
    let named: Vec<String> = at_the_web.collect();
    match named.is_empty() {
        true => run,
        false => format!("{run} '{THROUGH}{}'", named.join(",")),
    }
}

fn is_at_the_web(address: &str) -> bool {
    let host = (address.strip_prefix("wss://")).or_else(|| address.strip_prefix("ws://"));
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || ".-:[]".contains(letter);
    host.is_some_and(|host| !host.is_empty() && host.chars().all(is_plain))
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

fn seated(ctx: &QueryCtx) -> Result<Vec<Seated>, Error> {
    let env = ctx.env();
    let validators = env.role(role::VALIDATORS)?;
    let seated = match ctx.query(validators, &valset_contract::Query::Validators)? {
        valset_contract::Reply::Validators(seated) => seated,
        other => return Err(unexpected_reply(validators, "Validators", &other)),
    };
    let keys = seated.into_iter().filter_map(|key| Key::try_from(key).ok());
    keys.map(|key| {
        let web = web(ctx, validators, &key)?;
        Ok(Seated { key, web })
    })
    .collect()
}

fn web(ctx: &QueryCtx, validators: &str, key: &Key) -> Result<Option<String>, Error> {
    let asked = valset_contract::Query::Membership { key: key.to_vec() };
    match ctx.query(validators, &asked)? {
        valset_contract::Reply::Membership(membership) => Ok(membership
            .and_then(|membership| membership.address)
            .filter(|address| is_at_the_web(address))),
        other => Err(unexpected_reply(validators, "Membership", &other)),
    }
}

fn coordinators(ctx: &QueryCtx) -> Result<Coordinators, Error> {
    let env = ctx.env();
    let halo = env.role(role::HALO)?;
    match ctx.query(halo, &halo_contract::Query::Coordinators)? {
        halo_contract::Reply::Coordinators(listed) if listed.list.is_empty() => Err(wrong_state(
            "this network names no coordinator, so no line leads a computer to it from elsewhere: the validators' vote names one (halo's ChangeCoordinators)",
        )),
        halo_contract::Reply::Coordinators(listed) => Ok(listed),
        other => Err(unexpected_reply(halo, "Coordinators", &other)),
    }
}

/// The network's own link, or none where it would lead nowhere: no validator says that an introducer
/// takes the network's card.
fn link(
    ctx: &QueryCtx,
    chain: &str,
    introducers: &[Coordinator],
    secret: Key,
) -> Result<Option<NetworkLink>, Error> {
    let validators = whose_signatures_its_blocks_carry(ctx)?;
    if !is_found_by_link(ctx, &validators)? {
        return Ok(None);
    }
    let Some(founding) = founding(ctx)? else {
        return Ok(None);
    };
    let Some(network) = ChainId::of(chain, &founding.genesis) else {
        return Ok(None);
    };
    let trust = Trust {
        network: chain.to_owned(),
        epoch_length: founding.epoch_length,
        epoch: 0,
        validators,
    };
    let brings = Brings {
        lets: Lets::Invited(secret),
        genesis: founding.genesis,
        set: trust.set_by(ctx),
        introducers: introducers.to_vec(),
        computers: Vec::new(),
    };
    Ok(Some(NetworkLink {
        network,
        brings: Some(brings),
    }))
}

fn whose_signatures_its_blocks_carry(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    let env = ctx.env();
    let validators = env.role(role::VALIDATORS)?;
    match ctx.query(validators, &valset_contract::Query::EpochValidators)? {
        valset_contract::Reply::EpochValidators(signing) => Ok(signing),
        other => Err(unexpected_reply(validators, "EpochValidators", &other)),
    }
}

fn is_found_by_link(ctx: &QueryCtx, signing: &[Vec<u8>]) -> Result<bool, Error> {
    let env = ctx.env();
    let validators = env.role(role::VALIDATORS)?;
    for key in signing {
        let asked = valset_contract::Query::Speaks { key: key.clone() };
        let speaks = match ctx.query(validators, &asked)? {
            valset_contract::Reply::Speaks(speaks) => speaks,
            other => return Err(unexpected_reply(validators, "Speaks", &other)),
        };
        if speaks.iter().any(|name| name == FOUND_BY_LINK) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn founding(ctx: &QueryCtx) -> Result<Option<Founding>, Error> {
    let env = ctx.env();
    let validators = env.role(role::VALIDATORS)?;
    match ctx.query(validators, &valset_contract::Query::ProtocolStart)? {
        valset_contract::Reply::ProtocolStart(start) => {
            Ok(start.map(|start| start.founding().clone()))
        }
        other => Err(unexpected_reply(validators, "ProtocolStart", &other)),
    }
}

fn text(
    chain: String,
    seated: Vec<Seated>,
    listed: Coordinators,
    secret: Key,
) -> Result<String, Error> {
    let mut keys = seated.into_iter().map(|member| member.key);
    let node = keys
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
    let told = Told {
        node,
        chain,
        coordinators,
        sequence: listed.sequence,
        others: keys.collect(),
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
