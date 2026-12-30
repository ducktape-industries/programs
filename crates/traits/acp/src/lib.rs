//! The `acp` trait: which program speaks the Agent Client Protocol on a network, and so takes the turns of
//! every agent an adapter knows (`acp-adapter-trait`). Nothing is asked by it.
program::seat!("acp");

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
