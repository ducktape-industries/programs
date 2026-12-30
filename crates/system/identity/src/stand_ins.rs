//! The faces the network lends its people and agents: one that set no picture is shown with one of
//! these, chosen by its number, in every answer that tells its face. Its own record (`Get`) goes on
//! saying that it has none. The program's own code brings the ones lent until the network sets its
//! own.
use ::program::{BlobId, Error, ExecCtx, HashKind, QueryCtx, decoded, section};
use abi::open::Open;
use std::collections::BTreeSet;
use store::{Item, Map};

use crate::refusals::voted;
use crate::{AccountNumber, Known, Look, Nature, PageRequest, PageResponse, Shown, StandIn};

/// The custom section of the program's code that holds the faces it brings (`program/faces.rs`).
pub(crate) const FACES: &str = "ducktape.faces";

type Brought = (Vec<u8>, Vec<(Look, Vec<u8>)>);

pub(crate) const STAND_INS: Map<u64, StandIn> = Map::new("stand-in/");
pub(crate) const COUNT: Item<u64> = Item::new("stand-ins");

const LINES: &[u8] = b"stand-in/";
/// The lines a brought picture is held on until it is lent: letting go of a blob by its id would let
/// go of every line it is on, the one it is lent on too.
const BROUGHT: &[u8] = b"brought-stand-in/";

fn line(picture: BlobId) -> Vec<u8> {
    [LINES, &abi::encode(&picture)].concat()
}

pub(crate) fn set(ctx: &ExecCtx, faces: Vec<StandIn>) -> Result<(), Error> {
    if !crate::operators::moderating(ctx)? {
        return Err(voted(
            ctx,
            "the faces the network lends are set by its operators (Operators names them) or by the validators' vote".into(),
        ));
    }
    lend(ctx, faces)
}

fn lend(ctx: &ExecCtx, faces: Vec<StandIn>) -> Result<(), Error> {
    let lent = STAND_INS.all(ctx)?;
    let before: BTreeSet<BlobId> = lent.iter().flat_map(|(_, face)| pictures(face)).collect();
    let now: BTreeSet<BlobId> = faces.iter().flat_map(pictures).collect();
    for picture in now.difference(&before) {
        ctx.blob_hold_on(*picture, line(*picture))?;
    }
    for picture in before.difference(&now) {
        ctx.blob_release_lines(line(*picture));
    }
    for (at, _) in lent.iter().skip(faces.len()) {
        STAND_INS.remove(ctx, at);
    }
    for (at, face) in (0..).zip(&faces) {
        STAND_INS.put(ctx, &at, face);
    }
    COUNT.put(ctx, &(faces.len() as u64));
    Ok(())
}

/// Lends the faces the program's code brings, on a network that never set any. A change that waited to
/// be prepared lands while the programs role names the code before it, so a code that brings none is
/// answered as the cursor and passed over only once it is named again.
pub(crate) fn lend_those_brought(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
) -> Result<Option<Vec<u8>>, Error> {
    if COUNT.get(ctx)?.is_some() {
        return Ok(None);
    }
    let Some(code) = ctx.code_of(&ctx.env().program)? else {
        return Ok(None);
    };
    let Some(faces) = section::read(ctx, code, FACES).ok().flatten() else {
        let named = abi::encode(&code);
        return Ok((after.as_ref() != Some(&named)).then_some(named));
    };
    let brought: Vec<Brought> = decoded(crate::PROGRAM, FACES, &faces)?;
    let faces = (0..).zip(brought).map(|(at, face)| put(ctx, at, face));
    lend(ctx, faces.collect::<Result<_, Error>>()?)?;
    ctx.blob_release_lines(BROUGHT);
    Ok(None)
}

fn put(ctx: &ExecCtx, at: u64, (avatar, looks): Brought) -> Result<StandIn, Error> {
    let put = |look: Option<Look>, picture: Vec<u8>| {
        let line = [BROUGHT, &abi::encode(&(at, look))].concat();
        ctx.blob_put_on(HashKind::Sha256, "avatar", picture, line)
    };
    let avatar = put(None, avatar)?;
    let shown = |(look, picture)| {
        let picture = put(Some(look), picture)?;
        Ok(Shown { look, picture })
    };
    let looks = looks.into_iter().map(shown);
    Ok(StandIn {
        avatar,
        looks: looks.collect::<Result<_, Error>>()?,
    })
}

fn pictures(face: &StandIn) -> impl Iterator<Item = BlobId> {
    let looks = face.looks.iter().map(|shown| shown.picture);
    std::iter::once(face.avatar).chain(looks)
}

pub(crate) fn listed(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<StandIn>, Error> {
    Ok(STAND_INS.range(ctx, page)?.map(|(_, face)| face))
}

/// `known` as it is shown: with the picture, and the looks, it is lent for those it has none of.
pub(crate) fn worn(ctx: &QueryCtx, mut known: Known) -> Result<Known, Error> {
    let is_lent_one = matches!(known.nature(), Some(Nature::Person | Nature::Agent { .. }));
    let wears_its_own = known.avatar.is_some() | !is_lent_one;
    if wears_its_own {
        return Ok(known);
    }
    let Some(at) = lent_to(known.number, COUNT.get(ctx)?.unwrap_or_default()) else {
        return Ok(known);
    };
    if let Some(lent) = STAND_INS.get(ctx, &at)? {
        known.avatar = Some(lent.avatar);
        if known.looks.is_empty() {
            known.looks = lent.looks.iter().map(Open::of).collect();
        }
    }
    Ok(known)
}

/// Which of `count` faces account `number` is lent. Faces added after the last one go to accounts
/// that leave an earlier one for them; everyone else keeps theirs.
fn lent_to(number: AccountNumber, count: u64) -> Option<u64> {
    let doubled = count.checked_next_power_of_two()?;
    let at = number % doubled;
    match at < count {
        true => Some(at),
        false => (count > 0).then(|| at - doubled / 2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_differ_and_faces_added_later_move_only_those_who_take_them() {
        assert_eq!(lent_to(7, 0), None);
        assert_eq!(lent_to(7, 1), Some(0));
        let faces = |count| (0..500).map(move |number| lent_to(number, count).unwrap());
        for count in 1..70 {
            assert!(faces(count).all(|at| at < count), "{count}");
            let grown = faces(count).zip(faces(count + 1));
            for (number, (before, after)) in grown.enumerate() {
                assert!(before == after || after == count, "{number} of {count}");
            }
        }
        let together: BTreeSet<u64> = faces(64).skip(100).take(64).collect();
        assert_eq!(together.len(), 64);
    }
}
