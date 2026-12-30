//! The line that adds a computer: the command each begins with, which runs the script of whoever publishes
//! the Ducktape used here (`profile_trait::publisher`) and names the validators at a web address, and, for
//! whoever sends one op, what follows it with the invite's secret, which everyone can read here: the
//! network's own link (`ducklink::NetworkLink`), or, until a validator says that the link finds the
//! network, the text of core's `node_seal::reach`, unsigned, since a program has no node's key.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, wrong_state};
use abi::carrier::valset::FOUND_BY_LINK;
use abi::open::Open;
use abi::role::halo::{Coordinator, Coordinators};
use borsh::BorshSerialize;
use ducklink::{Brings, ChainId, Lets, NetworkLink};
use ed25519_dalek::SigningKey;
use light::Trust;
use profile_trait::{Publisher, publisher};
use store::Item;
use validators_role::{Computer, WhichComputers, computers, settings};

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
    let seated = computers(ctx, WhichComputers::Validators)?.into_iter();
    Ok(seated
        .filter_map(|computer| {
            let key = Key::try_from(computer.key).ok()?;
            let web = computer.address.filter(|address| is_at_the_web(address));
            Some(Seated { key, web })
        })
        .collect())
}

fn coordinators(ctx: &QueryCtx) -> Result<Coordinators, Error> {
    let listed = ctx.ask_role(halo_role::ask::Coordinators)?;
    match listed.list.is_empty() {
        true => Err(wrong_state(
            "this network names no coordinator, so no line leads a computer to it from elsewhere: the validators' vote names one (halo's ChangeCoordinators)",
        )),
        false => Ok(listed),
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
    let signing = computers(ctx, WhichComputers::Epoch)?;
    if !signing.iter().any(is_found_by_link) {
        return Ok(None);
    }
    let Some(start) = settings(ctx, None)?.start else {
        return Ok(None);
    };
    let founding = start.founding().clone();
    let Some(network) = ChainId::of(chain, &founding.genesis) else {
        return Ok(None);
    };
    let trust = Trust {
        network: chain.to_owned(),
        epoch_length: founding.epoch_length,
        epoch: 0,
        validators: signing.into_iter().map(|computer| computer.key).collect(),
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

fn is_found_by_link(computer: &Computer) -> bool {
    computer.speaks.iter().any(|name| name == FOUND_BY_LINK)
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
