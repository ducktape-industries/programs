//! Typed storage over `program`'s contexts, optional: `const` [`Map`]/[`Set`]/
//! [`Item`] descriptors whose keys encode through [`KeyCodec`] and whose
//! methods take the context (`CHANNELS.get(ctx, &id)`, `CHANNELS.put(ctx,
//! &id, &row)`), and the bounded, resumable [`PageRequest`]/[`PageResponse`]. A read
//! takes `&QueryCtx`, so an `&ExecCtx` serves it too; a write takes
//! `&ExecCtx`.

mod key;
pub mod labels;
mod mentions;
mod page;
pub mod progress;
pub mod standings;
mod table;

pub use key::KeyCodec;
pub use mentions::Mentions;
pub use page::{Cursor, LISTED, Listing, Page, PageRequest, PageResponse, PageRows};
pub use table::{Batch, Item, Kind, Map, Owned, Row, Set, Shrunk, placed_row};
