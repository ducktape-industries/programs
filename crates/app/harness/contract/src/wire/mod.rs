pub(crate) mod anthropic;
pub use anthropic::{messages_head, messages_model};
pub(crate) mod fold;
pub use fold::{ReadInput, fold};
pub(crate) mod harness;
pub use harness::{harness_model, json_head, summary_head};
pub(crate) mod heard;
pub use heard::heard_words;
pub(crate) mod notice;
use crate::Wire;
pub use notice::{
    CALL_CLOSED_EARLY, CALL_MAY_RUN, SYSTEM_CHANGED, SYSTEM_RESTORED, model_changes, notice_words,
};

pub fn summary_words(written: Wire, block: &str) -> String {
    match written {
        Wire::AnthropicMessages => anthropic::summary_words(block),
        Wire::Harness | Wire::Adapted => harness::summary_words(block),
    }
}
