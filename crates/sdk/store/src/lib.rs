//! Typed storage over `program`'s contexts, optional: `const` [`Map`]/[`Set`]/
//! [`Item`] descriptors whose keys encode through [`KeyCodec`] and whose
//! methods take the context (`CHANNELS.get(ctx, &id)`, `CHANNELS.put(ctx,
//! &id, &row)`), and the bounded, resumable [`PageRequest`]/[`PageResponse`]. A read
//! takes `&QueryCtx`, so an `&ExecCtx` serves it too; a write takes
//! `&ExecCtx`.

mod asked;
mod budget;
pub mod contents;
mod counted;
pub mod drawn;
pub mod ends;
pub mod found;
pub mod glance;
mod indexed;
mod key;
pub mod labels;
mod packed;
mod page;
pub mod progress;
mod reached;
mod renamed;
pub mod said;
pub mod sizes;
pub mod standings;
mod starting;
mod table;
pub mod things;
mod walk;

sentence::sentences!();

pub use budget::{Budget, FUEL_OF_A_PAGE};
pub use counted::Counted;
pub use indexed::Indexed;
pub use key::KeyCodec;
pub use page::{Cursor, LISTED, Listing, Page, PageRequest, PageResponse, PageRows};
pub use reached::{MoveReached, REACHED};
pub use renamed::{Name, Renamed};
pub use starting::{Starting, starting};
pub use table::{Batch, Item, Kind, Map, Owned, Row, Set, Shrunk, placed_row};
pub use walk::{Rows, all_pages};
