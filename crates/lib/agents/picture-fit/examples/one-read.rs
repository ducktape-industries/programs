//! One read of a picture as a module of its own, which `tests/main.rs` runs as a chain runs a program.
use std::sync::Mutex;

static FILE: Mutex<Vec<u8>> = Mutex::new(Vec::new());

#[unsafe(no_mangle)]
pub extern "C" fn room(size: usize) -> usize {
    let mut file = FILE.lock().unwrap();
    file.resize(size, 0);
    file.as_ptr().addr()
}

#[unsafe(no_mangle)]
pub extern "C" fn longest_side_of_the_copy() -> u32 {
    let fitted = picture_fit::fitted(&FILE.lock().unwrap());
    let copy = fitted.ok().and_then(|fitted| fitted.copy);
    copy.map_or(0, |copy| copy.side.0.max(copy.side.1))
}
