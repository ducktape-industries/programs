//! Where a row goes among its siblings: a position strictly between two others, as bytes that never
//! end in 0, so placing a row writes that row alone and never renumbers its siblings.

pub(crate) fn between(low: &[u8], high: Option<&[u8]>) -> Vec<u8> {
    let mut position = Vec::new();
    let mut high = high;
    let mut index = 0;
    loop {
        let low_digit = low.get(index).map_or(0, |byte| u16::from(*byte));
        let high_digit = match high {
            Some(high) => high.get(index).map_or(256, |byte| u16::from(*byte)),
            None => 256,
        };
        let gap = high_digit.saturating_sub(low_digit);
        if gap > 1 {
            position.push(((low_digit + high_digit) / 2) as u8);
            return position;
        }
        position.push(low_digit as u8);
        if gap == 1 {
            high = None;
        }
        index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::between;

    #[test]
    fn a_position_sorts_strictly_between_its_neighbours_and_never_ends_in_zero() {
        let cases: [(&[u8], Option<&[u8]>); 7] = [
            (&[], None),
            (&[], Some(&[1])),
            (&[128], None),
            (&[255], None),
            (&[5], Some(&[6])),
            (&[5], Some(&[5, 1])),
            (&[5, 255, 255], Some(&[6])),
        ];
        for (low, high) in cases {
            let position = between(low, high);
            assert!(position.as_slice() > low, "{position:?} after {low:?}");
            if let Some(high) = high {
                assert!(position.as_slice() < high, "{position:?} before {high:?}");
            }
            assert_ne!(position.last(), Some(&0));
        }
    }

    #[test]
    fn placing_first_again_and_again_keeps_the_order() {
        let mut first = between(&[], None);
        for _ in 0..200 {
            let before = between(&[], Some(&first));
            assert!(before < first);
            assert_ne!(before.last(), Some(&0));
            first = before;
        }
    }

    #[test]
    fn placing_between_the_same_two_again_and_again_keeps_the_order() {
        let low = between(&[], None);
        let mut high = between(&low, None);
        for _ in 0..200 {
            let middle = between(&low, Some(&high));
            assert!(low < middle);
            assert!(middle < high);
            high = middle;
        }
    }
}
