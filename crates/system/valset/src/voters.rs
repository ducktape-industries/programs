//! Which accounts cast the validators' votes: a validator votes by its node key, and the account that
//! manages the active program account that key sits on votes for it, or the user who holds the key. That
//! program account is the computer's own: no person signs as it.
use ::program::{AccountNumber, Error, QueryCtx};
use identity_role::{Kind, Known, Reference, Standing, ask};

/// The account a validator's key sits on, and who votes for it.
pub(crate) struct Seat {
    pub(crate) holder: AccountNumber,
    /// Whether that account acts: nobody votes for the validator while it doesn't.
    acts: bool,
    pub(crate) voter: Option<AccountNumber>,
}

impl Seat {
    pub(crate) fn of(known: &Known) -> Seat {
        let acts = known.standing == Standing::Active;
        let voter = match known.kind() {
            Some(Kind::User) => Some(known.number),
            Some(Kind::Program { manager, .. }) => Some(manager),
            Some(Kind::System(_) | Kind::Foreign { .. }) | None => None,
        };
        Seat {
            holder: known.number,
            acts,
            voter: voter.filter(|_| acts),
        }
    }
}

/// The seat of each of these keys, in their order, none for one that sits on no account.
pub(crate) fn seats(ctx: &QueryCtx, keys: &[Vec<u8>]) -> Result<Vec<Option<Seat>>, Error> {
    let are = keys.iter().cloned().map(Reference::Key).collect();
    let known = ctx.ask_role(ask::Who { are })?.into_iter();
    Ok(known.map(|known| Some(Seat::of(&known?.read()?))).collect())
}

pub(crate) fn seat_of(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Seat>, Error> {
    Ok(seats(ctx, &[key.to_vec()])?.pop().flatten())
}

/// The account the key sits on, none for one that doesn't act.
pub(crate) fn account_of(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let seat = seat_of(ctx, key)?.filter(|seat| seat.acts);
    Ok(seat.map(|seat| seat.holder))
}

/// Whether somebody votes for one of these validators by this account: its key sits there, or whoever
/// manages the account it sits on is this one.
pub(crate) fn votes_by(
    ctx: &QueryCtx,
    keys: &[Vec<u8>],
    account: AccountNumber,
) -> Result<bool, Error> {
    let seats = seats(ctx, keys)?;
    let mut voted_for = seats.iter().flatten().filter(|seat| seat.voter.is_some());
    Ok(voted_for.any(|seat| (seat.holder == account) | (seat.voter == Some(account))))
}

/// Those of these validators that an account votes for, each with whose.
pub(crate) fn voted_for(
    ctx: &QueryCtx,
    keys: Vec<Vec<u8>>,
) -> Result<Vec<(Vec<u8>, AccountNumber)>, Error> {
    let seats = seats(ctx, &keys)?;
    let voted_for = keys.into_iter().zip(seats);
    let voted_for = voted_for.filter_map(|(key, seat)| Some((key, seat?.voter?)));
    Ok(voted_for.collect())
}
