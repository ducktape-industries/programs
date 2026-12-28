//! The module's two exports: `room` for the bytes of a question, and `ask`, which takes a question's
//! words and bytes from there and answers where its own four numbers stand: the place and the length
//! of the answer's words, then of its bytes.
use crate::{Answer, answer};

fn left(bytes: Vec<u8>) -> [u32; 2] {
    let bytes = Box::leak(bytes.into_boxed_slice());
    [bytes.as_ptr() as u32, bytes.len() as u32]
}

/// What `room` left, filled.
fn taken(at: u32, size: u32) -> Vec<u8> {
    let bytes = std::ptr::slice_from_raw_parts_mut(at as *mut u8, size as usize);
    unsafe { Box::from_raw(bytes) }.into_vec()
}

#[unsafe(no_mangle)]
extern "C" fn room(size: u32) -> u32 {
    let [at, _] = left(vec![0; size as usize]);
    at
}

#[unsafe(no_mangle)]
extern "C" fn ask(words_at: u32, words_size: u32, bytes_at: u32, bytes_size: u32) -> u32 {
    let asked = taken(words_at, words_size);
    let Answer { words, bytes } = answer(&asked, taken(bytes_at, bytes_size));
    let [words_at, words_size] = left(words.to_string().into_bytes());
    let [bytes_at, bytes_size] = left(bytes);
    let stands = Box::leak(Box::new([words_at, words_size, bytes_at, bytes_size]));
    stands.as_ptr() as u32
}
