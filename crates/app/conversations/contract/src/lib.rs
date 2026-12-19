//! conversations' wire as the programs that host conversations speak it: a conversation's
//! address, a message's blocks and notices, and the access a host answers for its resources.
pub mod access;
pub mod address;
pub mod attributed;
pub mod citations;
pub mod message;
pub mod text;

pub use access::{
    Access, Carried, Event, Hand, Hooks, Label, Linked, Posted, Posting, Readers, Switch, Tags,
    Told,
};
pub use address::{Address, Part, Resource};
pub use message::{
    Block, Citation, CitationSource, EveryBlock, ListMarker, Mark, Notice, RoomMention, Span,
    every_block, list_depths, list_item, parse_message,
};
pub use text::{notice_text, plain_text};

pub use ::program::{AccountNumber, BlobId, NetworkId, Principal};
