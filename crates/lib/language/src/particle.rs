//! Which of a Korean particle's two forms follows a word, by how the word ends as it is read aloud.
const SYLLABLES: std::ops::RangeInclusive<char> = '가'..='힣';
const FINALS: u32 = 28;
const RIEUL: u32 = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ends {
    Open,
    Closed,
    InRieul,
}

fn ends(word: &str) -> Ends {
    let mut heard = word.chars().rev().filter(|letter| letter.is_alphanumeric());
    let Some(last) = heard.next() else {
        return Ends::Open;
    };
    match last.to_ascii_lowercase() {
        syllable if SYLLABLES.contains(&syllable) => {
            match (syllable as u32 - *SYLLABLES.start() as u32) % FINALS {
                0 => Ends::Open,
                RIEUL => Ends::InRieul,
                _ => Ends::Closed,
            }
        }
        '1' | '7' | '8' | 'l' => Ends::InRieul,
        '0' | '3' | '6' | 'm' | 'n' => Ends::Closed,
        'g' if heard
            .next()
            .is_some_and(|before| matches!(before, 'n' | 'N')) =>
        {
            Ends::Closed
        }
        _ => Ends::Open,
    }
}

/// `closed` after a word that ends in a consonant, `open` after any other. A form that only opens with 으 (으로/로) is
/// not taken after ㄹ.
pub(crate) fn after<'a>(word: &str, closed: &'a str, open: &'a str) -> &'a str {
    let only_opens = closed.strip_prefix('으') == Some(open);
    match ends(word) {
        Ends::Closed => closed,
        Ends::InRieul if !only_opens => closed,
        Ends::InRieul | Ends::Open => open,
    }
}
