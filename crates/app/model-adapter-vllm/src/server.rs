//! What vLLM's server does in its own way.
use chat_completions::Server;
use chat_completions::wire::Wrong;
use model_wire::Class;
use serde_json::Value;

pub enum Vllm {}

impl Server for Vllm {
    const PROVIDER: &'static str = "vllm";
    const NAME: &'static str = "vLLM";
    const REASONING: &'static str = "reasoning";

    /// A LoRA adapter's row names no window, only the model it is loaded over.
    fn window(row: &Value, rows: &[Value]) -> Option<u64> {
        let parent = || rows.iter().find(|other| other["id"] == row["parent"]);
        let own = row["max_model_len"].as_u64();
        own.or_else(|| parent()?["max_model_len"].as_u64())
    }

    fn class(wrong: &Wrong) -> Option<Class> {
        let overflows = wrong.says(&["maximum context length", "maximum model length"]);
        let blames_a_picture = wrong.says(&["not a multimodal model", "image(s) may be provided"]);
        match (overflows, blames_a_picture) {
            (true, _) => Some(Class::Overflow),
            (false, true) => Some(Class::Pictures),
            (false, false) => None,
        }
    }
}
