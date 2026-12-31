//! What opens in Account, at the program that carries its view.
const PHOTO: &str = "photo";

/// The editor alone. Opening it grants no access and picks no file.
pub fn photo(agent: u64) -> [String; 2] {
    [PHOTO.to_owned(), agent.to_string()]
}

pub fn photo_of(route: &str) -> Option<u64> {
    let (page, number) = route.split_once('/')?;
    match page {
        PHOTO => number.parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_address_of_one_photo_names_its_agent() {
        assert_eq!(photo_of(&photo(42).join("/")), Some(42));
        for other in ["account/42", "photo", "photo/", "photo/42/more"] {
            assert_eq!(photo_of(other), None);
        }
    }
}
