//! What people and agents do with a feed: follow one, change it, look at it again, and follow it no more.
use ::program::{
    AccountNumber, Error, ExecCtx, QueryCtx, Range, invalid, unauthorized, wrong_state,
};
use identity_contract::AsksAccount as _;
use ownership_contract::{Party, acts_for, network_owners};

use crate::state::{FeedRow, NAMED, followed, forget, keep, numbered};
use crate::{How, LEAST_EVERY, NAME_AT_MOST, looking, telling, upgrade};

pub(crate) fn follow(
    ctx: &ExecCtx,
    name: String,
    url: String,
    every: u32,
    how: Option<How>,
) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    may_be_named(ctx, &name)?;
    may_be_opened(&url)?;
    may_be_looked_at(every)?;
    let mut row = FeedRow {
        id: numbered(ctx)?,
        name,
        url,
        how: how.unwrap_or(How::Standard),
        every,
        by,
        followed: ctx.env().time,
        read: None,
        tag: None,
        looks: 0,
        look: None,
        booked: 0,
        next: None,
        trouble: None,
        overflowed: None,
    };
    NAMED.put(ctx, &row.name, &row.id);
    looking::asked_for(ctx, &mut row)?;
    keep(ctx, &row)
}

pub(crate) fn change(
    ctx: &ExecCtx,
    name: &str,
    url: Option<String>,
    every: Option<u32>,
    how: Option<How>,
) -> Result<(), Error> {
    let mut row = followed(ctx, name)?;
    may_change(ctx, &row)?;
    if let Some(every) = every {
        may_be_looked_at(every)?;
        row.every = every;
    }
    let url = url.unwrap_or_else(|| row.url.clone());
    let how = how.unwrap_or(row.how);
    if (&url, how) != (&row.url, row.how) {
        may_be_opened(&url)?;
        (row.url, row.how) = (url, how);
        (row.read, row.tag) = (None, None);
        (row.trouble, row.overflowed) = (None, None);
    }
    looking::asked_for(ctx, &mut row)?;
    keep(ctx, &row)
}

pub(crate) fn unfollow(ctx: &ExecCtx, name: &str) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let mut row = followed(ctx, name)?;
    may_change(ctx, &row)?;
    looking::given_up(ctx, &mut row, "it is followed no more")?;
    forget(ctx, &row)?;
    telling::ended(ctx, &row, by);
    upgrade::go_on(ctx)
}

/// The names below a path, all of them under one prefix of their keys.
pub(crate) fn below(path: &str) -> Range {
    const TEXT_ENDS: usize = 2;
    let mut below = NAMED.key(&format!("{path}/"));
    below.truncate(below.len() - TEXT_ENDS);
    Range::prefix(below)
}

fn may_be_named(ctx: &QueryCtx, name: &str) -> Result<(), Error> {
    if name.len() > NAME_AT_MOST || name.contains(char::is_control) {
        return Err(invalid(format!(
            "a feed's name is one line of at most {NAME_AT_MOST} bytes, so that every app opens a link to its entries"
        )));
    }
    let steps: Vec<&str> = name.split('/').collect();
    if ducklink::path(&ctx.env().program, &steps).is_none() {
        return Err(invalid(format!(
            "`{name}` is no name for a feed: it is one or more steps with a slash between, like library-releases/wasmtime, and none of them empty, . or .."
        )));
    }
    if let Some(number) = steps.iter().find(|step| ducklink::number(step).is_some()) {
        return Err(invalid(format!(
            "`{number}` can't be a step of a feed's name, since a number alone names an entry of one"
        )));
    }
    for ends in 1..steps.len() {
        let above = steps[..ends].join("/");
        if NAMED.has(ctx, &above) {
            return Err(wrong_state(format!(
                "`{above}` is a feed itself, so what is below it are its entries: take another name"
            )));
        }
    }
    if NAMED.has(ctx, &name.to_owned()) {
        return Err(wrong_state(format!(
            "`{name}` is followed already: change is how it is read from elsewhere"
        )));
    }
    match NAMED.scan(ctx, below(name).limit(1))?.pop() {
        Some((feed, _)) => Err(wrong_state(format!(
            "`{name}` is the path above `{feed}`, so no feed can have it for its name"
        ))),
        None => Ok(()),
    }
}

fn may_be_opened(url: &str) -> Result<(), Error> {
    let is_of_the_web = ["https://", "http://"]
        .iter()
        .any(|scheme| url.starts_with(scheme));
    match is_of_the_web {
        true => Ok(()),
        false => Err(invalid(format!(
            "`{url}` is no address a page is fetched from: it begins with https:// or http://"
        ))),
    }
}

fn may_be_looked_at(every: u32) -> Result<(), Error> {
    match every >= LEAST_EVERY {
        true => Ok(()),
        false => Err(invalid(format!(
            "every is the minutes between two looks, {LEAST_EVERY} at the least, and {every} were asked for"
        ))),
    }
}

fn may_change(ctx: &ExecCtx, row: &FeedRow) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    if row.by == by || is_an_owner(ctx, by)? {
        return Ok(());
    }
    Err(unauthorized(format!(
        "`{}` is changed and ended by whoever followed it and by the network's owners. {}",
        row.name,
        ctx.ask_account_to_sign(row.by, "this op")?
    )))
}

fn is_an_owner(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    match network_owners(ctx)? {
        Some(owners) => acts_for(ctx, &Party::Group(owners), account),
        None => Ok(false),
    }
}
