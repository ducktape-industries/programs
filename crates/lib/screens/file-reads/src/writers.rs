//! Who writes a path, as a view reads it: files keeps some paths to their owners (`files_trait::item`), and
//! ownership says whom the owner of the nearest one lets write.
use files_trait::{item, way_up};
use futures::future::try_join_all;
use ownership_role::{Of, Owned, ask, read};
use view::Host;
use view::host::Error;

/// The path that decides who writes, the one asked of or a folder above it, whose it is and whom they let.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub at: String,
    pub owned: Owned,
}

/// None where anyone writes.
pub async fn kept(host: &Host, path: &str) -> Result<Option<Kept>, Error> {
    let files = host.seat(files_trait::NAME).await?;
    let asked = way_up(path).map(|at| {
        let of = Of::Item {
            program: files.clone(),
            key: item(at),
        };
        host.query(ask::Rule {
            of,
            lets: Vec::new(),
        })
    });
    let rules = try_join_all(asked).await?;
    let mut decided = way_up(path).zip(rules);
    let nearest = decided.find_map(|(at, owned)| owned.map(|owned| (at.to_owned(), owned)));
    nearest
        .map(|(at, owned)| {
            Ok(Kept {
                at,
                owned: read(owned)?,
            })
        })
        .transpose()
}
