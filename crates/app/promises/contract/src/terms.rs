//! What a promise says: the sentence people agreed to keep, what counts for it and against it, how
//! many of the last few have to be kept, and who takes it up when it breaks.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, invalid};

/// The step of an address that any one step answers.
const ANY: &str = "*";

pub const SECOND: u64 = 1_000;

/// The most a promise's terms take, encoded: they are read with every one that is counted.
pub const TERMS_BYTES: usize = 4096;

/// What people agree on.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Terms {
    /// The sentence itself, in the words of those who agree on it.
    pub words: String,
    /// Why it is worth keeping.
    pub why: String,
    pub measure: Measure,
    pub share: Share,
    /// Whom to ask in order when it breaks and a taker has not answered.
    pub takers: Vec<AccountNumber>,
}

/// What a promise is measured by. An address is a duck:// path without the network, where a step
/// written `*` is any one step; a word is the `kind` its program announces there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Measure {
    /// Each announcement says by itself whether it was kept.
    AsTold {
        at: String,
        kept: Vec<String>,
        broken: Vec<String>,
    },
    /// What begins at an address has to come to something there in so many seconds. What comes in
    /// `broken` counts against it at once, and what comes in `off` calls it off.
    InTime {
        at: String,
        begins: Vec<String>,
        kept: Vec<String>,
        broken: Vec<String>,
        off: Vec<String>,
        seconds: u64,
    },
    /// What begins at an address becomes a task, which has to be done in so many seconds.
    Done {
        at: String,
        begins: Vec<String>,
        seconds: u64,
    },
    /// An account says each time whether it was kept, and has to say so every so many seconds.
    Reported {
        by: AccountNumber,
        seconds: Option<u64>,
    },
}

/// At least `kept` of the last `of`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Share {
    pub kept: u32,
    pub of: u32,
}

impl Share {
    pub fn may_break(&self) -> u32 {
        self.of.saturating_sub(self.kept)
    }
}

impl Measure {
    pub fn at(&self) -> Option<&str> {
        match self {
            Measure::AsTold { at, .. } | Measure::InTime { at, .. } | Measure::Done { at, .. } => {
                Some(at)
            }
            Measure::Reported { .. } => None,
        }
    }

    pub fn seconds(&self) -> Option<u64> {
        match self {
            Measure::AsTold { .. } => None,
            Measure::InTime { seconds, .. } | Measure::Done { seconds, .. } => Some(*seconds),
            Measure::Reported { seconds, .. } => *seconds,
        }
    }

    /// Whether what keeps it begins the next one, so that silence breaks it again and again.
    pub fn beats(&self) -> bool {
        match self {
            Measure::InTime { begins, kept, .. } => begins.iter().any(|word| kept.contains(word)),
            Measure::Reported { seconds, .. } => seconds.is_some(),
            Measure::AsTold { .. } | Measure::Done { .. } => false,
        }
    }

    pub fn counts_while_proposed(&self) -> bool {
        match self {
            Measure::AsTold { .. } | Measure::InTime { .. } | Measure::Reported { .. } => true,
            Measure::Done { .. } => false,
        }
    }

    fn needed_words(&self) -> Vec<(&'static str, &[String])> {
        match self {
            Measure::AsTold { kept, broken, .. } => vec![("kept", kept), ("broken", broken)],
            Measure::InTime { begins, kept, .. } => vec![("begins", begins), ("kept", kept)],
            Measure::Done { begins, .. } => vec![("begins", begins)],
            Measure::Reported { .. } => Vec::new(),
        }
    }
}

/// An address with a step or more left open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    /// The path above the first open step, where whoever listens hears all it takes.
    pub above: String,
    steps: Vec<Option<String>>,
}

impl Pattern {
    pub fn read(at: &str) -> Result<Pattern, Error> {
        let not_an_address = || {
            invalid(format!(
                "`{at}` is no address: write a program and its path without the network, with * for a step that may be any, like @ducktape-industries/forge/notes/change/*"
            ))
        };
        let at = at.trim();
        let steps: Vec<&str> = at.split('/').collect();
        let open_from = steps.iter().position(|step| *step == ANY);
        let (above, open) = steps.split_at(open_from.unwrap_or(steps.len()));
        let above = above.join("/");
        let (_, tail) = ducklink::parts(&above).ok_or_else(not_an_address)?;
        let read = |step: &&str| match *step {
            ANY => Some(None),
            step => {
                let (_, mut below) = ducklink::parts(&format!("{above}/{step}"))?;
                below.pop().map(Some)
            }
        };
        let open: Option<Vec<Option<String>>> = open.iter().map(read).collect();
        let mut steps: Vec<Option<String>> = tail.into_iter().map(Some).collect();
        steps.extend(open.ok_or_else(not_an_address)?);
        Ok(Pattern { above, steps })
    }

    /// Whether it names one address alone.
    pub fn is_one(&self) -> bool {
        self.steps.iter().all(Option::is_some)
    }

    /// Whether what stands at `tail`, below the pattern's own program, is one of what it names.
    pub fn takes(&self, tail: &[String]) -> bool {
        let as_long = tail.len() == self.steps.len();
        let mut pairs = self.steps.iter().zip(tail);
        as_long
            && pairs.all(|(step, named)| match step {
                Some(step) => step == named,
                None => true,
            })
    }
}

impl Terms {
    /// The terms as they are kept, or why nobody could tell whether they hold.
    pub fn checked(mut self) -> Result<Terms, Error> {
        self.words = self.words.trim().to_owned();
        self.why = self.why.trim().to_owned();
        if self.words.is_empty() {
            return Err(invalid(
                "a promise is a sentence: say in words what is to be kept",
            ));
        }
        let Share { kept, of } = self.share;
        let is_a_share = (1..=of).contains(&kept);
        if !is_a_share {
            return Err(invalid(format!(
                "a promise holds while at least so many of the last so many were kept, 1 or more of as many or more: {kept} of {of} is no share"
            )));
        }
        if self.takers.is_empty() {
            return Err(invalid(
                "takers names nobody: a broken promise is taken up by someone, so name at least one account",
            ));
        }
        if self.measure.seconds() == Some(0) {
            return Err(invalid("nothing is done in 0 seconds: give 1 or more"));
        }
        for (field, words) in self.measure.needed_words() {
            let says_something = words.iter().any(|word| !word.trim().is_empty());
            if !says_something {
                return Err(invalid(format!(
                    "{field} names no kind of announcement, so nothing would ever be counted: name at least one that the address's program announces there"
                )));
            }
        }
        if let Some(at) = self.measure.at() {
            Pattern::read(at)?;
        }
        let bytes = abi::encode(&self).len();
        if bytes > TERMS_BYTES {
            return Err(invalid(format!(
                "these terms take {bytes} bytes, and {TERMS_BYTES} are the most, since they are read with every one that is counted: say the sentence and why in fewer words, and link the page that says more"
            )));
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn takes(at: &str, address: &str) -> bool {
        let (_, tail) = ducklink::parts(address).unwrap();
        Pattern::read(at).unwrap().takes(&tail)
    }

    #[test]
    fn an_open_step_is_any_one_step_and_no_more() {
        assert!(takes("@o/forge/notes/change/*", "@o/forge/notes/change/7"));
        assert!(!takes("@o/forge/notes/change/*", "@o/forge/notes/change"));
        assert!(!takes(
            "@o/forge/notes/change/*",
            "@o/forge/notes/change/7/said"
        ));
        assert!(takes(
            "@o/forge/notes/commit/*/check/tests.toml%23all",
            "@o/forge/notes/commit/ab12/check/tests.toml%23all"
        ));
        assert!(!takes(
            "@o/forge/notes/commit/*/check/tests.toml%23all",
            "@o/forge/notes/commit/ab12/check/lint.toml"
        ));
        assert!(takes("@o/backup/nightly", "@o/backup/nightly"));
    }

    #[test]
    fn a_pattern_is_heard_above_its_first_open_step() {
        let above = |at: &str| Pattern::read(at).unwrap().above;
        assert_eq!(above("@o/forge/notes/change/*"), "@o/forge/notes/change");
        assert_eq!(above("@o/forge/*/change/*"), "@o/forge");
        assert_eq!(above("@o/backup/nightly"), "@o/backup/nightly");
        for wrong in ["", "*", "*/change/7", "@o/forge//change", "@o/forge/a b"] {
            assert!(Pattern::read(wrong).is_err(), "{wrong}");
        }
    }
}
