//! What is wrong in the forms that make an agent and change its setup: said at the field it is
//! about while that field is so, and at the form's end where no one field is.
use view::TextField;

/// A field that says itself what is wrong in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum At {
    Name,
    MaxTokens,
    Compaction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    At(At),
    Told(String),
}

impl At {
    fn words(self) -> &'static str {
        match self {
            At::Name => "Name the agent.",
            At::MaxTokens => "Max output tokens is a whole number, at least 1.",
            At::Compaction => "Compacts at is a whole number of tokens, at least 1, or empty.",
        }
    }

    fn takes(self, typed: &TextField) -> bool {
        match self {
            At::Name => name(typed).is_ok(),
            At::MaxTokens => max_tokens(typed).is_ok(),
            At::Compaction => compact_at(typed).is_ok(),
        }
    }

    pub(crate) fn says(self, sent: Option<&Problem>, typed: &TextField) -> Option<&'static str> {
        let was_sent = sent == Some(&Problem::At(self));
        let is_due = was_sent | !typed.text().trim().is_empty();
        let is_wrong = is_due & !self.takes(typed);
        is_wrong.then(|| self.words())
    }
}

impl Problem {
    pub(crate) fn told(&self) -> Option<String> {
        match self {
            Problem::At(_) => None,
            Problem::Told(words) => Some(words.clone()),
        }
    }
}

impl From<String> for Problem {
    fn from(words: String) -> Problem {
        Problem::Told(words)
    }
}

impl From<&str> for Problem {
    fn from(words: &str) -> Problem {
        Problem::Told(words.to_owned())
    }
}

pub(crate) fn name(typed: &TextField) -> Result<String, Problem> {
    let name = typed.text().trim().to_owned();
    match name.is_empty() {
        true => Err(Problem::At(At::Name)),
        false => Ok(name),
    }
}

pub(crate) fn max_tokens(typed: &TextField) -> Result<u32, Problem> {
    let max = typed.text().trim().parse::<u32>().ok();
    let max = max.filter(|max| *max > 0);
    max.ok_or(Problem::At(At::MaxTokens))
}

pub(crate) fn compact_at(typed: &TextField) -> Result<Option<u64>, Problem> {
    let text = typed.text();
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let at = text.parse::<u64>().ok();
    let at = at.filter(|at| *at > 0);
    at.map(Some).ok_or(Problem::At(At::Compaction))
}
