//! The link_previews contract as a reader meets it: the query `store::labels::query` writes,
//! encoded by the program's own schema section, answered and read by `store::labels::page`.
use std::collections::BTreeSet;

use program::{Env, Error, MockHost, Program};
use store::labels::Labelled;

pub fn read<P: Program>(
    host: &MockHost,
    reader: Env,
    paths: &[Vec<String>],
    limit: u64,
) -> Vec<Labelled>
where
    P::Op: borsh::BorshSchema,
    P::Query: borsh::BorshSchema,
    P::Reply: borsh::BorshSchema,
{
    read_by::<P>(paths, limit, |body| {
        let ctx = host.query(reader.clone());
        program::query::<P>(&ctx, body)?;
        Ok(host.take_response())
    })
}

pub fn read_by<P: Program>(
    paths: &[Vec<String>],
    limit: u64,
    mut answer: impl FnMut(&[u8]) -> Result<Vec<u8>, Error>,
) -> Vec<Labelled>
where
    P::Op: borsh::BorshSchema,
    P::Query: borsh::BorshSchema,
    P::Reply: borsh::BorshSchema,
{
    let program = P::NAME;
    let section = borsh::to_vec(&program::schema::interface::<P>())
        .unwrap_or_else(|e| panic!("{program}: its schema does not pack: {e}"));
    let interface = borsh_json::Interface::read(&section)
        .unwrap_or_else(|e| panic!("{program}: its schema section does not read: {e:?}"));
    let mut after = serde_json::Value::Null;
    let mut cursors = BTreeSet::new();
    let mut labels = Vec::new();
    loop {
        let query = store::labels::query(store::labels::QUERY, paths, &after, limit);
        let body = interface.encode_query(&query).unwrap_or_else(|e| {
            panic!("{program}: a reader's {query} does not encode by its schema: {e:?}")
        });
        let bytes =
            answer(&body).unwrap_or_else(|e| panic!("{program}: link_previews was refused: {e:?}"));
        let reply = interface.decode_reply(&bytes).unwrap_or_else(|e| {
            panic!("{program}: its link_previews reply does not decode: {e:?}")
        });
        let (items, next) =
            store::labels::page(store::labels::QUERY, &reply).unwrap_or_else(|| {
                panic!("{program}: its reply {reply} is not a page of (path, label)")
            });
        labels.extend(items);
        if next.is_null() {
            return labels;
        }
        let first_time_seen = cursors.insert(next.to_string());
        assert!(
            first_time_seen,
            "{program}: link_previews answered a cursor twice"
        );
        after = next;
    }
}
