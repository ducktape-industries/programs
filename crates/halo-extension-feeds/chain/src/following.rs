//! What people ask of a feed: an address read, its sample confirmed, a name, a time, another address,
//! a look now, and no more of it. A feed is the network's, as a task is: any account asks each of
//! these, and only what comes into it is somebody's alone, the computer's that reads it or the
//! account's that opened it to bring things itself.
use ::program::{Error, ExecCtx, invalid, unauthorized, wrong_state};
use awaits_contract::{Ending, Ends as _, WorkEnd};

use crate::state::{FEEDS, LEAVING, LOOKS, NEWS, SAMPLES, TOLD, feed, opened};
use crate::{
    Address, Confirmed, Feed, FeedId, Parts, Source, State, Thing, host_of, landing, looks, recipe,
    recipes,
};

const NAME: usize = 100;

fn named(name: &str) -> Result<String, Error> {
    let name = name.trim();
    let fits = !name.is_empty() && name.chars().count() <= NAME;
    match fits {
        true => Ok(name.to_owned()),
        false => Err(invalid(format!(
            "a feed is called something, in {NAME} letters at most"
        ))),
    }
}

fn minutes(every: u32) -> Result<u32, Error> {
    match every {
        0 => Err(invalid("a feed is read every so many minutes: 1 or more")),
        every => Ok(every),
    }
}

fn address_of(address: &str) -> Result<String, Error> {
    let address = recipe::spelled(address);
    let is_of_the_web = address.starts_with("https://") || address.starts_with("http://");
    let is_one_word = !address.contains(char::is_whitespace);
    let opens = is_of_the_web && is_one_word && host_of(&address).contains('.');
    match opens {
        true => Ok(address),
        false => Err(invalid(
            "a feed is read at a web address, like https://github.com/outline/outline/issues",
        )),
    }
}

fn read_from(feed: &Feed) -> Result<&Address, Error> {
    match &feed.source {
        Source::Read(address) => Ok(address),
        Source::Brought => Err(wrong_state(format!(
            "account {} brings what comes to feed {}, and no computer reads it: Try opens one that a computer reads",
            feed.by, feed.id
        ))),
    }
}

fn ends_once_read(ctx: &ExecCtx, feed: FeedId) -> Result<(), Error> {
    ctx.ending(Ending::later(&feed, landing::address(ctx, &[feed])))
}

pub(crate) fn try_an_address(
    ctx: &ExecCtx,
    address: &str,
    recipe: Option<String>,
) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let address = address_of(address)?;
    let found = recipes::for_address(ctx, &address, recipe)?;
    let id = opened(ctx)?;
    ends_once_read(ctx, id)?;
    let mut feed = Feed {
        id,
        name: host_of(&address),
        by,
        source: Source::Read(Box::new(Address {
            address,
            by,
            recipe: found.recipe,
            taught_by: found.taught_by,
            holes: found.holes,
            every: 15,
            confirmed: None,
            always: Vec::new(),
            newest: None,
            tag: None,
            read: None,
            next: None,
        })),
        state: State::Reading,
        things: 0,
        steps: 0,
    };
    looks::hand(ctx, &mut feed)?;
    FEEDS.put(ctx, &id, &feed);
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

pub(crate) fn confirm(
    ctx: &ExecCtx,
    id: FeedId,
    name: String,
    parts: Parts,
    every: u32,
) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let mut feed = feed(ctx, id)?;
    let is_asked = feed.state == State::Asked;
    let Source::Read(address) = &mut feed.source else {
        return Err(wrong_state(format!(
            "account {} brings what comes to feed {id}, so it is followed already and has no sample to confirm",
            feed.by
        )));
    };
    let Some(recipe) = address.recipe.as_mut().filter(|_| is_asked) else {
        return Err(wrong_state(format!(
            "feed {id} has no sample to confirm: Feed says how it stands, and Again has it read anew"
        )));
    };
    recipe.parts = parts;
    if let Some(lacking) = recipe.lacks() {
        return Err(invalid(lacking));
    }
    address.every = minutes(every)?;
    address.confirmed = Some(Confirmed {
        by,
        time: ctx.env().time,
    });
    (address.read, address.newest, address.tag) = (None, None, None);
    feed.name = named(&name)?;
    feed.state = State::Following { trouble: None };
    SAMPLES.remove(ctx, &id);
    looks::book_next(ctx, &mut feed)?;
    looks::hand(ctx, &mut feed)?;
    FEEDS.put(ctx, &id, &feed);
    Ok(())
}

pub(crate) fn change(
    ctx: &ExecCtx,
    id: FeedId,
    name: Option<String>,
    every: Option<u32>,
) -> Result<(), Error> {
    ctx.sender_account()?;
    let mut feed = feed(ctx, id)?;
    if let Some(name) = name {
        feed.name = named(&name)?;
    }
    if let Some(every) = every {
        read_from(&feed)?;
        read_every(ctx, &mut feed, minutes(every)?)?;
    }
    FEEDS.put(ctx, &id, &feed);
    Ok(())
}

fn read_every(ctx: &ExecCtx, feed: &mut Feed, every: u32) -> Result<(), Error> {
    let Source::Read(address) = &mut feed.source else {
        return Ok(());
    };
    let is_another = address.every != every;
    address.every = every;
    match is_another && feed.state.is_read_on() {
        true => looks::book_next(ctx, feed),
        false => Ok(()),
    }
}

pub(crate) fn again(
    ctx: &ExecCtx,
    id: FeedId,
    address: Option<String>,
    recipe: Option<String>,
) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let mut feed = feed(ctx, id)?;
    let held = read_from(&feed)?;
    let another = address.as_deref().map(address_of).transpose()?;
    let is_as_it_was = another.is_none() && recipe.is_none();
    let address = another.unwrap_or_else(|| held.address.clone());
    let (recipe, taught_by, holes) = match is_as_it_was && held.recipe.is_some() {
        true => (held.recipe.clone(), held.taught_by, held.holes.clone()),
        false => {
            let found = recipes::for_address(ctx, &address, recipe)?;
            (found.recipe, found.taught_by, found.holes)
        }
    };
    feed.source = Source::Read(Box::new(Address {
        address,
        by,
        recipe,
        taught_by,
        holes,
        next: None,
        ..held.clone()
    }));
    ends_once_read(ctx, id)?;
    read_anew(ctx, &mut feed)
}

fn read_anew(ctx: &ExecCtx, feed: &mut Feed) -> Result<(), Error> {
    looks::take_back(ctx, feed.id)?;
    SAMPLES.remove(ctx, &feed.id);
    feed.state = State::Reading;
    looks::hand(ctx, feed)?;
    FEEDS.put(ctx, &feed.id, feed);
    Ok(())
}

pub(crate) fn look(ctx: &ExecCtx, id: FeedId) -> Result<(), Error> {
    ctx.sender_account()?;
    let mut feed = feed(ctx, id)?;
    read_from(&feed)?;
    if LOOKS.has(ctx, &id) {
        return looks::hand_to_another(ctx, &feed);
    }
    match feed.state {
        State::Reading | State::Asked | State::Unread(_) => read_anew(ctx, &mut feed),
        State::Following { .. } | State::Failing(_) | State::Stopped(_) => {
            looks::hand(ctx, &mut feed)?;
            FEEDS.put(ctx, &id, &feed);
            Ok(())
        }
    }
}

pub(crate) fn unfollow(ctx: &ExecCtx, id: FeedId) -> Result<(), Error> {
    ctx.sender_account()?;
    let feed = feed(ctx, id)?;
    looks::take_back(ctx, id)?;
    ctx.end(&id, WorkEnd::withdrawn("It is followed no more"))?;
    FEEDS.remove(ctx, &id);
    SAMPLES.remove(ctx, &id);
    TOLD.remove(ctx, &id);
    NEWS.remove(ctx, &id);
    LEAVING.put(ctx, &id, &feed);
    landing::sweep_apart(ctx, id);
    Ok(())
}

pub(crate) fn open(ctx: &ExecCtx, name: String) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let id = opened(ctx)?;
    let feed = Feed {
        id,
        name: named(&name)?,
        by,
        source: Source::Brought,
        state: State::Following { trouble: None },
        things: 0,
        steps: 0,
    };
    FEEDS.put(ctx, &id, &feed);
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

pub(crate) fn bring(ctx: &ExecCtx, id: FeedId, things: Vec<Thing>) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let mut feed = feed(ctx, id)?;
    let is_theirs = feed.source == Source::Brought && feed.by == by;
    if !is_theirs {
        return Err(unauthorized(match feed.source {
            Source::Brought => format!(
                "account {} opened feed {id} and alone brings things to it: Open one of your own",
                feed.by
            ),
            Source::Read(_) => format!(
                "a computer of this network reads feed {id}, and nobody else puts things in it: Open one of your own to bring things to"
            ),
        }));
    }
    let is_its_beginning = feed.steps == 0;
    let last_brought = (!is_its_beginning).then_some(0);
    landing::land(ctx, &mut feed, things, last_brought)?;
    if is_its_beginning {
        TOLD.put(ctx, &id, &feed.steps);
    }
    FEEDS.put(ctx, &id, &feed);
    landing::tell_apart(ctx, &feed)
}
