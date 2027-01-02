//! A program that runs storages, less what is its own: `chain`, the places nodes' owners set and a
//! placement's words carried to blobs, and `placed`, the bodies taken, given and deleted there.
pub mod chain;
pub mod placed;
#[cfg(test)]
mod tests;
