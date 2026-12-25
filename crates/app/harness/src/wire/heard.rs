//! The one text a heard input reads as to a model: a line of keys, each left out when it has no
//! value, the last one when it was heard, then what was said.
use crate::envelope::HeardInput;

#[cfg(test)]
mod tests;
use harness_contract::heard_words;

pub(crate) fn heard_at(items: &[HeardInput], time: u64) -> String {
    let told = items
        .iter()
        .map(|told| crate::clock::dated(&heard_words(std::slice::from_ref(told)), time));
    told.collect::<Vec<_>>().join("\n\n")
}
