//! How much of a computer the network may use: what its owner said, which the computer's halo reads and
//! holds everything it starts to, and the most that halo says it can hold that to. `Lent` answers it beside
//! whether everyone may use the computer.
use crate::tables::SHARES;
use ::program::{Error, ExecCtx, QueryCtx, invalid, wrong_state};
use abi::open::Open;
use abi::role::halo::Share;
use store::Map;

use crate::place::OPEN;
use crate::placements::{claimed_signer, node, owned_by_sender};
use crate::{Later, Lent};

pub(crate) const MOST_LENT: Map<Vec<u8>, Open<Share>> = Map::new("most-lent/");

pub(crate) fn limit(ctx: &ExecCtx, key: Vec<u8>, to: &Open<Share>) -> Result<(), Error> {
    owned_by_sender(ctx, &key)?;
    let share = read(to)?;
    if share == Share::default() {
        SHARES.remove(ctx, &key);
        return Ok(());
    }
    let told = MOST_LENT.get(ctx, &key)?;
    let most = told.as_ref().map(read).transpose()?;
    for (kind, of) in KINDS {
        let Some(limit) = of(&share) else {
            continue;
        };
        if limit == 0 {
            return Err(invalid(format!(
                "a limit of no {kind} would leave every program on this computer waiting: leave {kind} out for no limit, and to have nothing run there switch its programs off (Unplace)"
            )));
        }
        match &most {
            None => {
                return Err(wrong_state(format!(
                    "this computer has not said that it can hold what the network runs there to a limit, so one on {kind} would not be kept: it says so by itself once its release can"
                )));
            }
            Some(most) if of(most).is_none() => {
                return Err(wrong_state(format!(
                    "this computer cannot hold what the network runs there to a limit on {kind}, as a Mac cannot on CPUs and memory, so one would not be kept"
                )));
            }
            Some(_) => {}
        }
    }
    SHARES.put(ctx, &key, &Open::of(&share));
    Ok(())
}

type Kind = (&'static str, fn(&Share) -> Option<u64>);

const KINDS: [Kind; 3] = [
    ("cpu", |share| share.cpu.map(u64::from)),
    ("memory", |share| share.memory),
    ("disk", |share| share.disk),
];

fn read(share: &Open<Share>) -> Result<Share, Error> {
    (share.read()).ok_or_else(|| invalid("this share does not read as one"))
}

pub(crate) fn lends(ctx: &ExecCtx, most: &Open<Share>) -> Result<(), Error> {
    let key = claimed_signer(ctx)?;
    MOST_LENT.put(ctx, &key, &Open::of(&read(most)?));
    Ok(())
}

pub(crate) fn lent(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Option<Open<Lent>>, Error> {
    match node(ctx, key)? {
        Some(_) => lent_of(ctx, key).map(Some),
        None => Ok(None),
    }
}

pub(crate) fn lent_of(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Open<Lent>, Error> {
    let lent = Lent {
        share: (SHARES.get(ctx, key)?).unwrap_or_else(|| Open::of(&Share::default())),
        most: MOST_LENT.get(ctx, key)?,
        anyone: Later(OPEN.has(ctx, key)),
    };
    Ok(Open::of(&lent))
}
