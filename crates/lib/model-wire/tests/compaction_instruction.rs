use model_wire::{Request, codex, fit};

#[test]
fn summary_instruction_survives_fitting_and_is_absent_by_default() {
    let legacy = serde_json::json!({"model":"test", "max_tokens":1, "messages":[]});
    let default: Request = serde_json::from_value(legacy).unwrap();
    assert_eq!(default.compaction_instruction, None);
    assert!(
        serde_json::to_value(&default)
            .unwrap()
            .get("compaction_instruction")
            .is_none()
    );
    let asked = Request {
        compaction_instruction: Some("Keep \"decisions\".\n한국어".into()),
        ..default
    };
    let fitted = fit::fit(&asked, codex::PROVIDER);
    assert_eq!(fitted.compaction_instruction, asked.compaction_instruction);
    assert_eq!(
        serde_json::from_value::<Request>(serde_json::to_value(&fitted).unwrap()).unwrap(),
        fitted
    );
}

#[test]
fn anthropic_summary_instruction_reaches_native_compaction_only() {
    let instruction = " \nKeep \"decisions\" — 雪\n ";
    let request: Request = serde_json::from_value(serde_json::json!({
        "model":"claude-test", "max_tokens":1024, "messages":[],
        "compaction_instruction":instruction,
    }))
    .unwrap();
    let fitted = fit::fit(&request, model_wire::anthropic::PROVIDER);
    let summary = model_wire::anthropic::body(&fitted, model_wire::anthropic::Ask::Summary);
    assert_eq!(
        summary["compaction"],
        serde_json::json!({
            "type": "summarize",
            "instructions": format!("{instruction}\n\nDo not call tools; respond with the summary text only."),
        })
    );
    let turn = model_wire::anthropic::body(&fitted, model_wire::anthropic::Ask::Turn);
    assert!(turn.get("compaction").is_none());
    assert!(turn.get("compaction_instruction").is_none());
    let default = Request {
        compaction_instruction: None,
        ..request
    };
    assert_eq!(
        model_wire::anthropic::body(&default, model_wire::anthropic::Ask::Summary)["compaction"],
        serde_json::json!({"type":"summarize"})
    );
}
