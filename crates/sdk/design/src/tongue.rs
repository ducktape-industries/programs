//! The language spoken now, its reader's where the one who speaks is written in it, and what a line says in each (the
//! view SDK's README, "The language a view speaks").
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tongue {
    #[default]
    English,
    Korean,
}

thread_local! {
    static SPOKEN: Cell<Tongue> = const { Cell::new(Tongue::English) };
}

impl Tongue {
    pub const fn tag(self) -> &'static str {
        match self {
            Tongue::English => "en",
            Tongue::Korean => "ko",
        }
    }

    pub fn spoken() -> Self {
        SPOKEN.get()
    }

    pub fn speak(self) {
        SPOKEN.set(self);
    }

    pub fn saying<T>(self, say: impl FnOnce() -> T) -> T {
        let spoken = SPOKEN.replace(self);
        let said = say();
        SPOKEN.set(spoken);
        said
    }
}

#[macro_export]
macro_rules! says {
    ($english:expr, $korean:expr $(,)?) => {
        $crate::says!($crate::Tongue::spoken(); $english, $korean)
    };
    ($tongue:expr; $english:expr, $korean:expr $(,)?) => {
        match $tongue {
            $crate::Tongue::English => $english,
            $crate::Tongue::Korean => $korean,
        }
    };
}

pub mod particle {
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

    fn after(word: &str, closed: &str, open: &str) -> String {
        match ends(word) {
            Ends::Open => format!("{word}{open}"),
            Ends::Closed | Ends::InRieul => format!("{word}{closed}"),
        }
    }

    pub fn subject(word: &str) -> String {
        after(word, "이", "가")
    }

    pub fn object(word: &str) -> String {
        after(word, "을", "를")
    }

    pub fn topic(word: &str) -> String {
        after(word, "은", "는")
    }

    pub fn with(word: &str) -> String {
        after(word, "과", "와")
    }

    pub fn toward(word: &str) -> String {
        match ends(word) {
            Ends::Closed => format!("{word}으로"),
            Ends::Open | Ends::InRieul => format!("{word}로"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::particle;

    #[test]
    fn a_word_takes_the_particle_its_ending_asks_for() {
        let said = |word: &str| {
            [
                particle::subject(word),
                particle::object(word),
                particle::topic(word),
                particle::with(word),
                particle::toward(word),
            ]
            .join(" ")
        };
        assert_eq!(said("구름"), "구름이 구름을 구름은 구름과 구름으로");
        assert_eq!(said("오리"), "오리가 오리를 오리는 오리와 오리로");
        assert_eq!(said("서울"), "서울이 서울을 서울은 서울과 서울로");
        assert_eq!(said("tech"), "tech가 tech를 tech는 tech와 tech로");
        assert_eq!(said("Kevin"), "Kevin이 Kevin을 Kevin은 Kevin과 Kevin으로");
        assert_eq!(
            said("design"),
            "design이 design을 design은 design과 design으로"
        );
        assert_eq!(particle::subject("engineering"), "engineering이");
        assert_eq!(particle::subject("“구름”"), "“구름”이");
        assert_eq!(particle::toward("T-21"), "T-21로");
        assert_eq!(particle::object("v3"), "v3을");
        assert_eq!(particle::object(""), "를");
    }
}
