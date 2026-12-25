//! Summary metering preserves reported billing evidence without reusing context size.
use model_wire::{Summarized, Usage, anthropic};
use serde_json::json;

#[test]
fn legacy_summaries_do_not_gain_fabricated_usage_or_change_on_roundtrip() {
    let value = json!({"text":"summary", "lane":{"provider":"p", "model":"m"}, "tokens":7});
    let summary: Summarized = serde_json::from_value(value).unwrap();
    assert_eq!(summary.usage, None);
    assert_eq!(summary.model, None);
    let encoded = serde_json::to_value(summary).unwrap();
    assert!(encoded.get("usage").is_none());
    assert!(encoded.get("model").is_none());
}

#[test]
fn summary_counts_use_reported_complete_usage_and_do_not_invent_missing_inputs() {
    let usage = anthropic::summary_usage(&json!({"input_tokens":12,"output_tokens":3,"cache_read_input_tokens":9,"cache_creation_input_tokens":4})).unwrap();
    assert_eq!(
        usage,
        Usage {
            input: 12,
            output: 3,
            cache_read: 9,
            cache_write: 4
        }
    );
    assert_eq!(
        anthropic::summary_usage(&json!({"iterations":[{"type":"compaction","output_tokens":7}]})),
        None
    );
    assert_eq!(anthropic::summary_usage(&json!({})), None);
}

#[test]
fn complete_iterations_are_what_a_summary_cost_and_stand_before_an_aggregate_that_leaves_them_out()
{
    let iterations = json!({"iterations":[{"input_tokens":10,"output_tokens":2},{"input_tokens":4,"output_tokens":3,"cache_read_input_tokens":5}]});
    let cost = Some(Usage {
        input: 14,
        output: 5,
        cache_read: 5,
        cache_write: 0,
    });
    assert_eq!(anthropic::summary_usage(&iterations), cost);
    let mut both = iterations;
    both["input_tokens"] = json!(0);
    both["output_tokens"] = json!(0);
    assert_eq!(anthropic::summary_usage(&both), cost);
    both["iterations"] = json!([{"type":"compaction","output_tokens":7}]);
    both["input_tokens"] = json!(99);
    assert_eq!(anthropic::summary_usage(&both).unwrap().input, 99);
}

#[test]
fn codex_summary_metering_distinguishes_missing_partial_and_genuinely_zero_usage() {
    for (value, expected) in [
        (json!({}), None),
        (json!({"output_tokens":7}), None),
        (
            json!({"input_tokens":0,"output_tokens":0}),
            Some(Usage::default()),
        ),
        (
            json!({"input_tokens":10,"output_tokens":7,"input_tokens_details":{"cached_tokens":3}}),
            Some(Usage {
                input: 7,
                output: 7,
                cache_read: 3,
                cache_write: 0,
            }),
        ),
    ] {
        let mut fold = model_wire::codex::Fold::new("requested-alias");
        assert_eq!(fold.reported_usage(), None);
        let events=fold.event(&json!({"type":"response.completed","response":{"model":"reported-model","usage":value}}).to_string());
        assert!(events.iter().any(
            |event| matches!(event,model_wire::Event::Reply(reply) if reply.model=="reported-model")
        ));
        assert_eq!(fold.reported_usage(), expected);
    }
}
