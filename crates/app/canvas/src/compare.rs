//! How this program's wasm compares bytes: two ids, two keys, two slices. The compiler has a `memcmp`
//! of its own for wasm that takes one byte at a time, and a query pays for each. A canvas's ids
//! begin alike, so to find one among thirty thousand cost ten thousand of fuel. The compiler's is
//! weak, so the linker takes the one `canvas-program` names, which is this and goes by eight. The
//! name stands there alone: whatever links it exports it, and a view or a describe module that
//! exports more than its own is refused.

/// Under 0 or over it, as the first byte that differs is less in `one` or more, and 0 where none
/// does.
///
/// # Safety
///
/// `size` bytes can be read at `one`, and as many at `other`.
pub unsafe fn compared(one: *const u8, other: *const u8, size: usize) -> i32 {
    const EIGHT: usize = size_of::<u64>();
    let mut at = 0;
    while at + EIGHT <= size {
        // SAFETY: these eight end no later than `size`.
        let [own, others] =
            [one, other].map(|from| unsafe { from.add(at).cast::<[u8; EIGHT]>().read() });
        if u64::from_ne_bytes(own) != u64::from_ne_bytes(others) {
            // The first byte is the one that counts most.
            return match u64::from_be_bytes(own) < u64::from_be_bytes(others) {
                true => -1,
                false => 1,
            };
        }
        at += EIGHT;
    }
    while at < size {
        // SAFETY: `at` is less than `size`.
        let (own, others) = unsafe { (*one.add(at), *other.add(at)) };
        if own != others {
            return i32::from(own) - i32::from(others);
        }
        at += 1;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::compared;

    #[test]
    fn it_says_what_a_slice_says_wherever_the_first_difference_is() {
        for size in 0..40 {
            let one = vec![7u8; size];
            // SAFETY: both are that long.
            let says = |other: &[u8]| unsafe { compared(one.as_ptr(), other.as_ptr(), size) };
            assert_eq!(says(&one.clone()), 0);
            for at in 0..size {
                for (first, then) in [(0, 255), (255, 0), (6, 8), (8, 6), (128, 7)] {
                    let mut other = one.clone();
                    other[at] = first;
                    // What comes later does not count.
                    other[at + 1..].fill(then);
                    let by_the_slice = one.cmp(&other) as i32;
                    assert_eq!(says(&other).signum(), by_the_slice, "{size} bytes, {at}");
                }
            }
        }
    }
}
