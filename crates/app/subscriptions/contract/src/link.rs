//! Where a visit to Now starts. Both addresses name the same screen.
use crate::NOW;

const WAITS: &str = "waits";

pub fn waits() -> [String; 2] {
    [NOW.to_owned(), WAITS.to_owned()]
}

pub fn seeks_wait(route: &str) -> Option<bool> {
    match route {
        NOW => Some(false),
        _ => (route.split_once('/') == Some((NOW, WAITS))).then_some(true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_count_asks_for_the_first_request() {
        assert_eq!(seeks_wait(NOW), Some(false));
        assert_eq!(seeks_wait(&waits().join("/")), Some(true));
        for other in ["", "waits", "now/", "now/waits/more", "other/waits"] {
            assert_eq!(seeks_wait(other), None);
        }
    }
}
