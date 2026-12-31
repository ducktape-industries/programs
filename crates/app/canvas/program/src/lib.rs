//! The `canvas` program's wasm: its exports over the `canvas` crate.
program::export_awaiting!(canvas::Canvas);

/// The names the compiler calls to compare bytes by, in place of its own (`canvas::compare`).
#[cfg(target_arch = "wasm32")]
mod linked {
    /// # Safety
    ///
    /// As `compared`, by which the compiler calls it.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn memcmp(one: *const u8, other: *const u8, size: usize) -> i32 {
        // SAFETY: whoever calls says so.
        unsafe { canvas::compare::compared(one, other, size) }
    }

    /// The same for whoever asks only whether any byte differs.
    ///
    /// # Safety
    ///
    /// As `compared`, by which the compiler calls it.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn bcmp(one: *const u8, other: *const u8, size: usize) -> i32 {
        // SAFETY: whoever calls says so.
        unsafe { canvas::compare::compared(one, other, size) }
    }
}
