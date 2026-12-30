//! The `software` trait: which program shows what the network runs and what is new for it, so that a screen opens
//! it there. Nothing is asked by it: a link names a program, so a view that leads there follows who fills `NAME`
//! (`cx.follow_seat`) and mints the link at that one (`Seat::mint`).
program::seat!("software");

/// The path of `program`'s own page there: the parts of the name it runs by.
pub fn page_of(program: &str) -> Vec<&str> {
    program.split('/').collect()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
