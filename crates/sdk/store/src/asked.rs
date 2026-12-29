//! A question every program answers for its own duck:// link paths, asked by another on chain by the
//! query's name alone, at the tags its live code gives it: of one path, or of many at once.
use borsh::BorshDeserialize;
use borsh::schema::BorshSchemaContainer;
use program::{Error, QueryCtx, invalid, schema, section};

use crate::page::Page;
use crate::{PageRequest, PageResponse};

type Answer<T> = (Vec<String>, Option<T>);

/// What a program answers for one of its paths, or none where no code of that name runs or its code
/// has no such query.
pub(crate) fn one<T: BorshDeserialize>(
    ctx: &QueryCtx,
    program: &str,
    query: &str,
    path: Vec<String>,
) -> Result<Option<Option<T>>, Error> {
    let said = each::<PageResponse<Answer<T>>>(ctx, program, query, vec![path])?;
    Ok(said.map(|said| said.into_iter().next().and_then(|(_, said)| said)))
}

/// What a program answers for each of its paths, page by page as it answers them.
pub(crate) fn each<P: Page + BorshDeserialize>(
    ctx: &QueryCtx,
    program: &str,
    query: &str,
    paths: Vec<Vec<String>>,
) -> Result<Option<Vec<P::Row>>, Error> {
    let Some((asks, answers)) = tags(ctx, program, query)? else {
        return Ok(None);
    };
    let limit = paths.len() as u64;
    let mut page = PageRequest::first(limit);
    let mut said = Vec::new();
    loop {
        let answer = ctx.query_raw(program, abi::encode(&(asks, &paths, &page)))?;
        let answered = answer
            .split_first()
            .filter(|(tag, _)| **tag == answers)
            .and_then(|(_, page)| abi::decode::<P>(page).ok())
            .ok_or_else(|| {
                invalid(format!(
                    "{program} answers {query} otherwise than its contract"
                ))
            })?;
        let (items, next) = answered.into_parts();
        said.extend(items);
        if next.is_none() {
            return Ok(Some(said));
        }
        page = PageRequest::resume(next, limit);
    }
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
