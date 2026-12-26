//! How well a row fits what a person typed to find it by name, for whoever finds rows and whoever
//! orders them.
use crate::fold;

/// The weakest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    /// The typed letters stand in the caption, in order.
    Caption,
    /// The typed letters stand in the title, in order.
    Letters,
    /// A word of the title starts with what was typed.
    Word,
    /// The title starts with what was typed.
    Start,
}

impl Fit {
    /// Of a row to what was typed, folded ([`fold`]); none where it does not fit at all.
    pub fn of(folded: &str, title: &str, caption: &str) -> Option<Self> {
        let title = fold(title);
        let starts_a_word = title
            .split(|letter: char| !letter.is_alphanumeric())
            .any(|word| word.starts_with(folded));
        [
            (title.starts_with(folded), Self::Start),
            (starts_a_word, Self::Word),
            (in_order(&title, folded), Self::Letters),
            (in_order(&fold(caption), folded), Self::Caption),
        ]
        .into_iter()
        .find_map(|(fits, fit)| fits.then_some(fit))
    }
}

fn in_order(text: &str, folded: &str) -> bool {
    let mut rest = text.chars();
    folded
        .split_whitespace()
        .flat_map(str::chars)
        .all(|wanted| rest.any(|seen| seen == wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_that_starts_so_fits_best_then_a_word_then_letters_in_order_then_the_caption() {
        let fit = |typed: &str| Fit::of(&fold(typed), "Release Notes", "Ducktape app");
        assert_eq!(fit("rel"), Some(Fit::Start));
        assert_eq!(fit("NOT"), Some(Fit::Word));
        assert_eq!(fit("rls nts"), Some(Fit::Letters));
        assert_eq!(fit("duck"), Some(Fit::Caption));
        assert_eq!(fit("zebra"), None);
        assert_eq!(fit("ton"), None, "the letters are there, out of order");
        assert!(Fit::Start > Fit::Word && Fit::Word > Fit::Letters && Fit::Letters > Fit::Caption);
    }

    #[test]
    fn a_word_typed_as_whole_syllables_finds_the_one_kept_as_letters() {
        let kept_apart =
            "\u{110b}\u{116f}\u{11af}\u{1109}\u{1166} \u{1106}\u{1169}\u{110b}\u{1175}\u{11b7}";
        assert_eq!(Fit::of(&fold("월세"), kept_apart, ""), Some(Fit::Start));
    }
}
