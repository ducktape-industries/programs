//! The storage-bucket program's contract: `storage_words` under the id it runs by here, and the
//! settings that name a bucket that speaks S3.
pub use storage_words::*;

pub const PROGRAM: &str = "ducktape-industries/storage-bucket";
pub const LANE: &str = "ducktape-industries/storage-bucket/bodies";
/// The settings that name the server, the bucket and the key that opens it.
pub const ADDRESS: &str = "address";
pub const BUCKET: &str = "bucket";
pub const KEY_ID: &str = "key_id";
pub const SECRET_KEY: &str = "secret_key";

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
}
