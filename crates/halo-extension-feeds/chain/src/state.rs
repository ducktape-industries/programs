//! Every table feeds keeps: each feed with its sample, the look each node has in hand, the newest of
//! each thing with its places in the orders it is read in, and the recipes taught here.
use ::program::schema::Table;
use ::program::{Error, ExecCtx, QueryCtx, not_found};
use store::{Item, Map, Set};

use crate::{Feed, FeedId, Handed, Held, Look, Sample, Taught};

pub const LAST: Item<FeedId> = Item::new("last");
pub const FEEDS: Map<FeedId, Feed> = Map::new("feeds/");
pub const SAMPLES: Map<FeedId, Sample> = Map::new("samples/");
/// A feed that is no longer followed, until all that came of it is taken away.
pub const LEAVING: Map<FeedId, Feed> = Map::new("leaving/");

/// The newest look handed out, and the one each feed waits for.
pub const LOOKED: Item<u64> = Item::new("looked");
pub const LOOKS: Map<FeedId, Look> = Map::new("looks/");
/// What each node has in hand, a look another was handed since among them until the node says what it
/// came to, and how many that is.
pub const HANDED: Map<(Vec<u8>, FeedId), Handed> = Map::new("handed/");
pub const HOLDS: Map<Vec<u8>, u64> = Map::new("holds/");

pub const THINGS: Map<(FeedId, u64), Held> = Map::new("things/");
pub const NUMBERS: Map<(FeedId, String), u64> = Map::new("numbers/");
pub const MOVED: Map<(FeedId, u64), u64> = Map::new("moved/");
pub const AHEAD: Set<(FeedId, u64, u64)> = Set::new("ahead/");
/// The step up to which each feed's moves are told, and the feeds whose standing is to be told.
pub const TOLD: Map<FeedId, u64> = Map::new("told/");
pub const NEWS: Set<FeedId> = Set::new("news/");

pub const RECIPES: Map<String, Taught> = Map::new("recipes/");
/// Each taught recipe under the hosts its addresses are at, `*` where a hole stands for one.
pub const AT_HOST: Set<(String, String)> = Set::new("at-host/");

pub const TABLES: &[Table] = &[
    LAST.table(),
    FEEDS.table(),
    SAMPLES.table(),
    LEAVING.table(),
    LOOKED.table(),
    LOOKS.table(),
    HANDED.table(),
    HOLDS.table(),
    THINGS.table(),
    NUMBERS.table(),
    MOVED.table(),
    AHEAD.table(),
    TOLD.table(),
    NEWS.table(),
    RECIPES.table(),
    AT_HOST.table(),
];

pub(crate) fn feed(ctx: &QueryCtx, id: FeedId) -> Result<Feed, Error> {
    FEEDS.get(ctx, &id)?.ok_or_else(|| {
        not_found(format!(
            "there is no feed {id}: Feeds lists the ones there are"
        ))
    })
}

pub(crate) fn opened(ctx: &ExecCtx) -> Result<FeedId, Error> {
    let id = LAST.get(ctx)?.unwrap_or(0) + 1;
    LAST.put(ctx, &id);
    Ok(id)
}
