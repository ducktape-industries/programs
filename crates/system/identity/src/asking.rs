//! Devices that ask to join an account: the place each request stands at, and the answers it took,
//! which only the two devices that share its code read.
use ::program::{Error, ExecCtx, QueryCtx, Scheme, invalid, not_found, wrong_state};
use abi::open::Open;
use store::{Item, Map};

use crate::rules::{OF_KEY, already_belongs};
use crate::{
    ANSWERS_A_REQUEST_TAKES, ASKING_PLACES, Asked, Asking, AskingAnswer, HELLO_BYTES,
    LONGEST_SEALED_CONSENT,
};

pub(crate) const ASKING: Map<u64, Asking> = Map::new("asking/");
pub(crate) const ASKING_AT: Map<Vec<u8>, u64> = Map::new("asking-at/");
pub(crate) const ASKING_ANSWERS: Map<(u64, u32), AskingAnswer> = Map::new("asking-answer/");
pub(crate) const NEXT_REQUEST: Item<u64> = Item::new("next-request");

pub(crate) fn ask(ctx: &ExecCtx, scheme: Scheme, hello: Vec<u8>) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    refuse_longer("hello", &hello, HELLO_BYTES)?;
    if OF_KEY.has(ctx, &key) {
        return Err(already_belongs());
    }
    forget(ctx, &key)?;
    let request = NEXT_REQUEST.get(ctx)?.unwrap_or(0);
    NEXT_REQUEST.put(ctx, &(request + 1));
    let place = place_of(request);
    if let Some(older) = ASKING.get(ctx, &place)? {
        ASKING_AT.remove(ctx, &older.key);
    }
    ASKING_AT.put(ctx, &key, &place);
    let asking = Asking {
        request,
        key,
        scheme,
        hello,
        answered: 0,
        takes: ANSWERS_A_REQUEST_TAKES,
    };
    ASKING.put(ctx, &place, &asking);
    ctx.set_return_data(abi::encode(&Asked { request, place }));
    Ok(())
}

pub(crate) fn stop(ctx: &ExecCtx, request: u64) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let standing = standing(ctx, request)?.filter(|asking| asking.key == key);
    if standing.is_none() {
        return Err(stands_no_more());
    }
    forget(ctx, &key).map(drop)
}

pub(crate) fn answer(
    ctx: &ExecCtx,
    request: u64,
    hello: Vec<u8>,
    sealed: Vec<u8>,
) -> Result<(), Error> {
    refuse_longer("hello", &hello, HELLO_BYTES)?;
    refuse_longer("sealed", &sealed, LONGEST_SEALED_CONSENT)?;
    let mut asking = standing(ctx, request)?.ok_or_else(stands_no_more)?;
    if asking.answered >= asking.takes {
        return Err(wrong_state(
            "this request took every answer it takes: get a new code on the device that asks",
        ));
    }
    let place = place_of(request);
    ASKING_ANSWERS.put(
        ctx,
        &(place, asking.answered),
        &AskingAnswer { hello, sealed },
    );
    asking.answered += 1;
    ASKING.put(ctx, &place, &asking);
    Ok(())
}

pub(crate) fn at(ctx: &QueryCtx, place: u64) -> Result<Option<Open<Asking>>, Error> {
    Ok(ASKING.get(ctx, &place)?.map(Open::from))
}

pub(crate) fn answers(
    ctx: &QueryCtx,
    request: u64,
    from: u32,
    limit: u32,
) -> Result<Vec<Open<AskingAnswer>>, Error> {
    let answered = standing(ctx, request)?.map_or(0, |asking| asking.answered);
    let place = place_of(request);
    (from..answered.min(from.saturating_add(limit)))
        .map(|nth| {
            ASKING_ANSWERS
                .get(ctx, &(place, nth))?
                .map(Open::from)
                .ok_or_else(|| not_found("an answer this request counts is not kept"))
        })
        .collect()
}

pub(crate) fn forget(ctx: &ExecCtx, key: &Vec<u8>) -> Result<bool, Error> {
    let Some(place) = ASKING_AT.get(ctx, key)? else {
        return Ok(false);
    };
    ASKING.remove(ctx, &place);
    ASKING_AT.remove(ctx, key);
    Ok(true)
}

fn standing(ctx: &QueryCtx, request: u64) -> Result<Option<Asking>, Error> {
    let at_its_place = ASKING.get(ctx, &place_of(request))?;
    Ok(at_its_place.filter(|asking| asking.request == request))
}

fn refuse_longer(name: &str, part: &[u8], longest: usize) -> Result<(), Error> {
    if part.len() > longest {
        return Err(invalid(format!(
            "{} bytes are more than a device sends as {name}, at most {longest}",
            part.len()
        )));
    }
    Ok(())
}

fn place_of(request: u64) -> u64 {
    request % ASKING_PLACES
}

fn stands_no_more() -> Error {
    not_found(
        "no such request to join stands: its device was let in, took it back, asked again or lost its place to a later one",
    )
}
