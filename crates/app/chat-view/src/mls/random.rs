//! The randomness MLS draws on in a view: one ChaCha20 stream seeded from host.random, behind
//! getrandom's custom backends (0.2 for RustCrypto's generator, 0.4 for hpke-rs).
use rand_chacha::ChaCha20Rng;
use rand_core::{Rng, SeedableRng};
use std::cell::RefCell;

thread_local! {
    static RANDOM: RefCell<Option<ChaCha20Rng>> = const { RefCell::new(None) };
}

pub(crate) fn seeded() -> bool {
    RANDOM.with(|random| random.borrow().is_some())
}

pub(crate) fn seed(bytes: [u8; 32]) {
    RANDOM.with(|random| *random.borrow_mut() = Some(ChaCha20Rng::from_seed(bytes)));
}

pub(crate) fn bytes<const N: usize>() -> Option<[u8; N]> {
    let mut bytes = [0; N];
    fill(&mut bytes).then_some(bytes)
}

fn fill(bytes: &mut [u8]) -> bool {
    RANDOM.with(|random| match random.borrow_mut().as_mut() {
        Some(random) => {
            random.fill_bytes(bytes);
            true
        }
        None => false,
    })
}

#[cfg(target_arch = "wasm32")]
#[unsafe(export_name = "__getrandom_v03_custom")]
unsafe fn getrandom_0_4_backend(dest: *mut u8, len: usize) -> Result<(), getrandom::Error> {
    unsafe { dest.write_bytes(0, len) };
    match fill(unsafe { std::slice::from_raw_parts_mut(dest, len) }) {
        true => Ok(()),
        false => Err(getrandom::Error::UNSUPPORTED),
    }
}

#[cfg(target_arch = "wasm32")]
fn getrandom_0_2_backend(dest: &mut [u8]) -> Result<(), getrandom02::Error> {
    match fill(dest) {
        true => Ok(()),
        false => Err(getrandom02::Error::UNSUPPORTED),
    }
}

#[cfg(target_arch = "wasm32")]
getrandom02::register_custom_getrandom!(getrandom_0_2_backend);
