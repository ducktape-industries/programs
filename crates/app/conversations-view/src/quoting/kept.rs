//! The quote a draft keeps, on this device and on the account. Its link is always in `quote`, which a
//! view that quotes only whole messages reads. Only a part adds `quoted_words` beside it.
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::Quoting;

#[derive(Serialize, Deserialize)]
struct Kept<T> {
    quote: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quoted_words: Option<T>,
}

pub(crate) fn serialize<S: Serializer>(quote: &Option<Quoting>, s: S) -> Result<S::Ok, S::Error> {
    let held = quote.as_ref();
    Kept {
        quote: held.map(Quoting::link),
        quoted_words: held.and_then(Quoting::part),
    }
    .serialize(s)
}

pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Quoting>, D::Error> {
    let kept = Kept::<String>::deserialize(d)?;
    Ok(kept.quote.map(|link| match kept.quoted_words {
        Some(words) => Quoting::Part { link, words },
        None => Quoting::Whole(link),
    }))
}
