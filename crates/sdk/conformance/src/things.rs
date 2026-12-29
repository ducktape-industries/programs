//! The two questions of a program's things (`store::things`) as a sidebar meets them: written by
//! `store`, encoded by the program's own schema section, answered, and read by `store`.
use std::collections::BTreeMap;

use program::{Env, Error, MockHost, Program};
use serde_json::Value;
use store::things::{self, Thing};

use crate::labels::Asked;

fn answer<P: Program>(host: &MockHost, reader: Env, body: &[u8]) -> Result<Vec<u8>, Error> {
    program::query::<P>(&host.query(reader), body)?;
    Ok(host.take_response())
}

/// What the program says of each of `paths`, in their order.
pub fn of<P: Program>(host: &MockHost, reader: Env, paths: &[&[&str]]) -> Vec<Option<Thing>>
where
    P::Op: borsh::BorshSchema,
    P::Query: borsh::BorshSchema,
    P::Reply: borsh::BorshSchema,
{
    let paths: Vec<Vec<String>> = (paths.iter())
        .map(|path| path.iter().map(|step| (*step).to_owned()).collect())
        .collect();
    let limit = paths.len() as u64;
    let query = store::labels::query(things::QUERY, &paths, &Value::Null, limit);
    let reply = Asked::of::<P>().answered(&query, |body| answer::<P>(host, reader, body));
    let (items, next) = store::labels::page::<Thing>(things::QUERY, &reply)
        .unwrap_or_else(|| panic!("{}: its reply {reply} is no page of things", P::NAME));
    assert!(next.is_null(), "{}: a page of all paths goes on", P::NAME);
    let said: BTreeMap<_, _> = items.into_iter().collect();
    paths.iter().map(|path| said[path].clone()).collect()
}

/// All the program lists for `reader`, asked `limit` at a time.
pub fn listed<P: Program>(host: &MockHost, reader: Env, limit: u64) -> Vec<Thing>
where
    P::Op: borsh::BorshSchema,
    P::Query: borsh::BorshSchema,
    P::Reply: borsh::BorshSchema,
{
    let asked = Asked::of::<P>();
    let (mut listed, mut after) = (Vec::new(), None);
    loop {
        let query = things::listed_query(after.as_ref(), limit);
        let reply = asked.answered(&query, |body| answer::<P>(host, reader.clone(), body));
        let (page, next) = things::listed_page(&reply)
            .unwrap_or_else(|| panic!("{}: its reply {reply} is no page of things", P::NAME));
        listed.extend(page);
        assert!(
            next.is_none() | (next != after),
            "{}: links_listed answered a cursor twice",
            P::NAME
        );
        after = next;
        if after.is_none() {
            return listed;
        }
    }
}
