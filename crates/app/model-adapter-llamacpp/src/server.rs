//! What llama.cpp's server does in its own way.
use chat_completions::Server;
use chat_completions::wire::Wrong;
use model_wire::Class;
use serde_json::Value;

pub enum LlamaCpp {}

impl Server for LlamaCpp {
    const PROVIDER: &'static str = "llamacpp";
    const NAME: &'static str = "llama.cpp";
    const REASONING: &'static str = "reasoning_content";

    fn window(row: &Value, _: &[Value]) -> Option<u64> {
        row["meta"]["n_ctx"].as_u64()
    }

    fn class(wrong: &Wrong) -> Option<Class> {
        let too_long = wrong.kind.as_deref() == Some("exceed_context_size_error");
        let overflows = too_long || wrong.says(&["context size"]);
        let blames_a_picture = wrong.says(&["image input", "multimodal"]);
        match (overflows, blames_a_picture) {
            (true, _) => Some(Class::Overflow),
            (false, true) => Some(Class::Pictures),
            (false, false) => None,
        }
    }
}
