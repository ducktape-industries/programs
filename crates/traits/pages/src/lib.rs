//! The `pages` trait: which program keeps the documents people write and read, so that a screen knows that a
//! link of its leads to one. Nothing is asked by it.
program::seat!("pages");

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
