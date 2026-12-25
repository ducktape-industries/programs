//! The room each person is seated in as their account is made: the one room the network's owners or
//! the validators' vote name for it, or none. Chat hears of each account from identity through the
//! subscriptions role, and only while a room is named.
use ::program::{Error, ExecCtx, QueryCtx, Reply as Wanted, invalid, unauthorized, wrong_state};
use identity_contract::{USER_CREATED_KIND, UserCreated};
use ownership_contract::{Party, acts_for, network_owners};
use store::Item;
use subscriptions_contract::{Announcement, Op as Subscriptions, seated};

use crate::state::channel;
use crate::{ChannelId, ChannelRow, Principal, rules};

pub(crate) const NEWCOMERS_ROOM: Item<ChannelId> = Item::new("newcomers-room");

pub(crate) fn set(ctx: &ExecCtx, named: Option<ChannelId>) -> Result<(), Error> {
    by_the_vote_or_an_owner(ctx)?;
    match named {
        Some(id) => name(ctx, id),
        None => clear(ctx),
    }
}

fn name(ctx: &ExecCtx, id: ChannelId) -> Result<(), Error> {
    let room = channel(ctx, &id)?;
    rules::not_dm(&room)?;
    if !takes_newcomers(&room) {
        return Err(wrong_state(format!(
            "#{id} is archived or members-only, so no newcomer would be seated there: name a room open to every poster"
        )));
    }
    let (Some(subscriptions), Some(address)) = (seated(ctx.env()), identitys_address(ctx)?) else {
        return Err(wrong_state(
            "no program fills the subscriptions role, so chat would hear of no new account",
        ));
    };
    NEWCOMERS_ROOM.put(ctx, &id);
    let subscribe = Subscriptions::Subscribe {
        address,
        deliver: crate::announced_as(),
    };
    ctx.emit(subscriptions, &subscribe, Wanted::None);
    Ok(())
}

fn clear(ctx: &ExecCtx) -> Result<(), Error> {
    NEWCOMERS_ROOM.remove(ctx);
    if let (Some(subscriptions), Some(address)) = (seated(ctx.env()), identitys_address(ctx)?) {
        let unsubscribe = Subscriptions::Unsubscribe { address };
        ctx.emit(subscriptions, &unsubscribe, Wanted::None);
    }
    Ok(())
}

fn identitys_address(ctx: &QueryCtx) -> Result<Option<String>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    Ok(ducklink::path(&identity, &[]))
}

fn takes_newcomers(room: &ChannelRow) -> bool {
    !room.archived && rules::seats_by_anyone(room, true)
}

fn by_the_vote_or_an_owner(ctx: &ExecCtx) -> Result<(), Error> {
    if ctx.env().authority().is_ok() {
        return Ok(());
    }
    let Some(group) = network_owners(ctx)? else {
        return Err(unauthorized(
            "the room newcomers are seated in is named by a member of the network's owners group or the validators' vote, and this network has no owners group yet: ownership's NameOwners names it",
        ));
    };
    let account = ctx.sender_account()?;
    match acts_for(ctx, &Party::Group(group), account)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "account {account} is no member of group {group}, the network's owners, who name the room newcomers are seated in. {}",
            ctx.env().ask_to_sign("one of them", "this op")
        ))),
    }
}

pub(crate) fn announced(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
    let from_the_role = match seated(ctx.env()) {
        Some(subscriptions) => ctx.sent_by_program(&subscriptions)?,
        None => false,
    };
    if !from_the_role {
        return Err(unauthorized(
            "only the subscriptions role hands chat an activity",
        ));
    }
    if !a_person_came(ctx, &activity)? {
        return Ok(());
    }
    let Some(id) = NEWCOMERS_ROOM.get(ctx)? else {
        return Ok(());
    };
    let room = channel(ctx, &id)?;
    if !takes_newcomers(&room) {
        return Ok(());
    }
    let UserCreated { account } = abi::decode(&activity.event)
        .map_err(|_| invalid("a user-created activity carries identity's UserCreated"))?;
    let newcomer = Principal::Account(account);
    crate::ops::seat_joining(ctx, &room, newcomer.clone(), &newcomer)
}

fn a_person_came(ctx: &QueryCtx, activity: &Announcement) -> Result<bool, Error> {
    let Some(program) = activity.program() else {
        return Ok(false);
    };
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let of_identity = ctx.same_program(&program, &identity)?;
    Ok(of_identity && activity.kind == USER_CREATED_KIND)
}
