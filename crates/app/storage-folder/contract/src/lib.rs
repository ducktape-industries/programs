//! The storage-folder program's contract: `storage_words` under the id it runs by here, and the
//! settings that name a folder on a node.
pub use storage_words::*;

pub const PROGRAM: &str = "ducktape-industries/storage-folder";
pub const LANE: &str = "ducktape-industries/storage-folder/bodies";
/// The setting that names the folder.
pub const FOLDER: &str = "folder";

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
}
