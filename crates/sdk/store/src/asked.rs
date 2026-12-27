//! A question every program answers for its own duck:// link paths, asked by another on chain by the
//! query's name alone, at the tags its live code gives it.
use borsh::BorshDeserialize;
use borsh::schema::BorshSchemaContainer;
use program::{Error, QueryCtx, invalid, schema, section};

use crate::{PageRequest, PageResponse};

type Answers<T> = PageResponse<(Vec<String>, Option<T>)>;

/// What a program answers for one of its paths, or none where no code of that name runs or its code
/// has no such query.
pub(crate) fn one<T: BorshDeserialize>(
    ctx: &QueryCtx,
    program: &str,
    query: &str,
    path: Vec<String>,
) -> Result<Option<Option<T>>, Error> {
    let Some((asks, answers)) = tags(ctx, program, query)? else {
        return Ok(None);
    };
    let page = PageRequest {
        after: None,
        limit: Some(1),
    };
    let answer = ctx.query_raw(program, abi::encode(&(asks, vec![path], page)))?;
    let page = answer
        .split_first()
        .filter(|(tag, _)| **tag == answers)
        .and_then(|(_, page)| abi::decode::<Answers<T>>(page).ok())
        .ok_or_else(|| {
            invalid(format!(
                "{program} answers {query} otherwise than its contract"
            ))
        })?;
    let said = page.items.into_iter().next();
    Ok(Some(said.and_then(|(_, said)| said)))
}

fn tags(ctx: &QueryCtx, program: &str, query: &str) -> Result<Option<(u8, u8)>, Error> {
    let Some(code) = ctx.code_of(program)? else {
        return Ok(None);
    };
    let Some(interface) = section::read(ctx, code, schema::SECTION)? else {
        return Ok(None);
    };
    let interface: Option<BorshSchemaContainer> = abi::decode(&interface).ok();
    Ok(interface.and_then(|interface| schema::tags(&interface, query)))
}
