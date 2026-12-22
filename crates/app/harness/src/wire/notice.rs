//! The one text a notice of harness's own reads as to a model: `harness`, its kind and its keys on
//! the first line, each left out when it has no value, then what it carries.

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use harness_contract::{
    CALL_CLOSED_EARLY, CALL_MAY_RUN, SYSTEM_CHANGED, SYSTEM_RESTORED,
};
pub(crate) use harness_contract::{model_changes, notice_words};
