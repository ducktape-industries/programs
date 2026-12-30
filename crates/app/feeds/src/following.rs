//! What people and agents do with a feed: follow one, or open one and hand its page in, say that it reads
//! right, change it, look at it again, and follow it no more.
use ::program::{
    AccountNumber, Error, ExecCtx, QueryCtx, Range, invalid, unauthorized, wrong_state,
};
use identity_contract::AsksAccount as _;
use ownership_contract::{Party, acts_for, network_owners};

use crate::state::{
    FOUND, FeedRow, HANDED_IN, LATEST, NAMED, SAMPLES, followed, forget, keep, keep_handed_in,
    numbered,
};
use crate::{
    HandedIn, How, LEAST_EVERY, NAME_AT_MOST, Why, looking, reading, services, telling, upgrade,
};

pub(crate) fn follow(
    ctx: &ExecCtx,
    name: String,
    url: String,
    every: u32,
    how: Option<How>,
) -> Result<(), Error> {
    let mut row = named_anew(ctx, name, url, every, how)?;
    looking::asked_for(ctx, &mut row)?;
    keep(ctx, &row)
}

pub(crate) fn open(
    ctx: &ExecCtx,
    name: String,
    url: String,
    every: u32,
    how: Option<How>,
) -> Result<(), Error> {
    let row = named_anew(ctx, name, url, every, how)?;
    wait_for_its_page(ctx, &row)?;
    keep(ctx, &row)
}

/// Has a feed wait for a first page from whoever follows it, who sees from what is known of the service
/// which page that is.
fn wait_for_its_page(ctx: &ExecCtx, row: &FeedRow) -> Result<(), Error> {
    let since = ctx.env().time;
    keep_handed_in(ctx, row.id, &HandedIn { since, last: None })?;
    let may_be_known = row.how == How::Standard;
    let known = may_be_known.then(|| services::known(&row.url));
    if let Some(found) = known.flatten() {
        FOUND.put(ctx, &row.id, &found);
    }
    Ok(())
}

pub(crate) fn hand_in(ctx: &ExecCtx, name: &str, page: String) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let row = followed(ctx, name)?;
    let Some(handed_in) = HANDED_IN.get(ctx, &row.id)? else {
        return Err(wrong_state(format!(
            "`{name}` is looked at from here, so nobody hands its page in: open is how you follow one of your own to do that"
        )));
    };
    if row.by != by {
        return Err(unauthorized(format!(
            "the page of `{name}` is handed in by whoever opened it alone, since what it says rests on their word. {}",
            ctx.ask_account_to_sign(row.by, "this op")?
        )));
    }
    looking::handed_in(ctx, row, handed_in, page)
}

fn named_anew(
    ctx: &ExecCtx,
    name: String,
    url: String,
    every: u32,
    how: Option<How>,
) -> Result<FeedRow, Error> {
    let by = ctx.sender_account()?;
    may_be_named(ctx, &name)?;
    let url = opened(url)?;
    may_be_looked_at(every)?;
    let how = how.unwrap_or(How::Standard);
    may_be_read(&how)?;
    let row = FeedRow {
        id: numbered(ctx)?,
        name,
        url,
        how,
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
    begins(ctx, &row);
    Ok(row)
}

/// Gives a name to the feed that has a number now. What is read by a description is a sample at first.
fn begins(ctx: &ExecCtx, row: &FeedRow) {
    NAMED.put(ctx, &row.name, &row.id);
    if matches!(row.how, How::List(_)) {
        SAMPLES.insert(ctx, &row.id);
    }
}

/// From then on it is looked at. Where its page is handed in, what comes after the sample is news at once.
pub(crate) fn confirm(ctx: &ExecCtx, name: &str) -> Result<(), Error> {
    ctx.sender_account()?;
    let mut row = followed(ctx, name)?;
    if !SAMPLES.has(ctx, &row.id) {
        return Err(wrong_state(format!(
            "`{name}` waits for nobody to say that it reads right"
        )));
    }
    let handed_in = HANDED_IN.get(ctx, &row.id)?;
    let was_read = match &handed_in {
        Some(handed_in) => handed_in.last.is_some(),
        None => row.look.is_none() && row.trouble.is_none(),
    };
    if !was_read {
        return Err(wrong_state(format!(
            "`{name}` was not read yet, so nobody can have seen whether it reads right: feed says how it stands"
        )));
    }
    SAMPLES.remove(ctx, &row.id);
    row.read = handed_in.and_then(|handed_in| handed_in.last);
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
    let is_handed_in = HANDED_IN.has(ctx, &row.id);
    if let Some(every) = every {
        may_be_looked_at(every)?;
        row.every = every;
    }
    let how = how.filter(|how| *how != row.how);
    how.as_ref().map(may_be_read).transpose()?;
    let url = url.map(opened).transpose()?;
    let url = url.unwrap_or_else(|| row.url.clone());
    let is_elsewhere = url != row.url || no_longer_there(ctx, &row)?;
    let is_read_anew = how.is_some() || is_elsewhere;
    if how.is_some() || is_elsewhere && says_how_entries_stand(ctx, &row)? {
        looking::given_up(ctx, &mut row, "it is read another way")?;
        forget(ctx, &row)?;
        row.id = numbered(ctx)?;
        row.how = how.unwrap_or(row.how);
        begins(ctx, &row);
        upgrade::go_on(ctx)?;
    }
    if is_read_anew {
        from_elsewhere(ctx, &mut row, url);
        if is_handed_in {
            wait_for_its_page(ctx, &row)?;
        }
    }
    looking::asked_for(ctx, &mut row)?;
    keep(ctx, &row)
}

fn from_elsewhere(ctx: &ExecCtx, row: &mut FeedRow, url: String) {
    FOUND.remove(ctx, &row.id);
    row.url = url;
    (row.read, row.tag) = (None, None);
    (row.trouble, row.overflowed) = (None, None);
}

/// Whether entries of a feed stand some way. What becomes of those is told by the page they came from
/// alone, so none of them outlasts a change to another.
fn says_how_entries_stand(ctx: &QueryCtx, row: &FeedRow) -> Result<bool, Error> {
    let first = LATEST.scan(ctx, LATEST.prefix_of(&row.id).limit(1))?;
    Ok(!first.is_empty())
}

/// Whether the page that stood for a feed no longer does, so it is looked for again: what was found in
/// place of the address has moved, or it has grown too long and there is a shorter one.
fn no_longer_there(ctx: &QueryCtx, row: &FeedRow) -> Result<bool, Error> {
    let found = FOUND.get(ctx, &row.id)?;
    let why = row.trouble.as_ref().map(|trouble| &trouble.why);
    Ok(match why {
        Some(Why::Status { status: 404 | 410 } | Why::NoFeed { .. }) => found.is_some(),
        Some(Why::TooLong) => {
            let at = found.as_ref().map_or(&row.url, |found| &found.at);
            services::shorter(at).is_some()
        }
        _ => false,
    })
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

/// An address as a page is fetched from it. Calendars also have one that begins with webcal://.
fn opened(url: String) -> Result<String, Error> {
    let url = match url.strip_prefix("webcal://") {
        Some(place) => format!("https://{place}"),
        None => url,
    };
    let is_of_the_web = ["https://", "http://"]
        .iter()
        .any(|scheme| url.starts_with(scheme));
    if !is_of_the_web {
        return Err(invalid(format!(
            "`{url}` is no address a page is fetched from: it begins with https:// or http://"
        )));
    }
    match services::is_a_key(&url) {
        false => Ok(url),
        true => Err(invalid(
            "whoever has this address reads what is not open to all, and everybody here reads each address that is followed",
        )),
    }
}

fn may_be_read(how: &How) -> Result<(), Error> {
    match how {
        How::Standard => Ok(()),
        How::List(list) => reading::may_be_read_by(list).map_err(invalid),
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
