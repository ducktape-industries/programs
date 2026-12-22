//! Where a block stands among its siblings: a position key that sorts between its neighbours',
//! so placing a block writes its own row alone.

pub fn between(low: Option<&[u8]>, high: Option<&[u8]>) -> Vec<u8> {
    let mut key = Vec::new();
    let (mut low, mut high) = (low, high);
    let mut at = 0;
    loop {
        let below = low
            .and_then(|low| low.get(at))
            .map_or(0, |&digit| u16::from(digit));
        let above = high.map_or(256, |high| {
            high.get(at).map_or(0, |&digit| u16::from(digit))
        });
        if above == below {
            key.push(below as u8);
        } else if above - below >= 2 {
            let middle = (below + above) / 2;
            key.push(middle as u8);
            if middle != 1 {
                return key;
            }
            (low, high) = (None, None);
        } else if below == 0 {
            key.push(above as u8);
            low = None;
        } else {
            key.push(below as u8);
            high = None;
        }
        at += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::between;

    fn ends_well(key: &[u8]) -> bool {
        let no_zero = key.iter().all(|&digit| digit != 0);
        let not_one = key.last().is_some_and(|&digit| digit != 1);
        no_zero & not_one
    }

    #[test]
    fn a_key_sorts_between_its_neighbours_however_often_one_spot_is_split() {
        let mut keys = vec![between(None, None)];
        for round in 0..400 {
            let at = round % (keys.len() + 1);
            let low = at.checked_sub(1).map(|at| keys[at].as_slice());
            let high = keys.get(at).map(Vec::as_slice);
            let key = between(low, high);
            assert!(ends_well(&key), "{key:?}");
            assert!(
                low.is_none_or(|low| low < key.as_slice()),
                "{low:?} {key:?}"
            );
            assert!(
                high.is_none_or(|high| key.as_slice() < high),
                "{key:?} {high:?}"
            );
            keys.insert(at, key);
        }
    }

    #[test]
    fn always_before_the_first_or_after_the_last_stays_short() {
        let mut first = between(None, None);
        let mut last = first.clone();
        for _ in 0..200 {
            first = between(None, Some(&first));
            last = between(Some(&last), None);
            assert!(ends_well(&first) & ends_well(&last));
        }
        assert!(first.len() < 40, "{}", first.len());
        assert!(last.len() < 40, "{}", last.len());
    }
}
