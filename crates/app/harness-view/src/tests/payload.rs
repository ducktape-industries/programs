use super::*;

#[test]
fn selected_payload_is_plain_readable_exact_and_dismissible_on_both_layouts() {
    let raw = "{\"text\":\"first\\nsecond <script>\",\"nested\":{\"ok\":true},\"empty\":[]}";
    for touch in [false, true] {
        let mut net = Net::default();
        net.frames
            .iter_mut()
            .find(|(thread, frame)| *thread == 7 && frame.seq == 3)
            .unwrap()
            .1
            .body = Body::Result {
            call: "toolu_01".into(),
            tool: "forge_log".into(),
            text: raw.into(),
            failed: true,
        };
        let (mut cx, _) = seated(net, EDDY);
        cx.simulate_touch(touch);
        cx.run_until_parked();
        for id in [
            "agent-12",
            "agent-tab-conversations",
            "thread-7",
            "payload-result-3",
        ] {
            cx.simulate_click(id);
            cx.run_until_parked();
        }
        assert!(
            cx.find(if touch {
                "payload-sheet"
            } else {
                "payload-panel"
            })
            .is_some()
        );
        assert!(cx.has_text("first\nsecond <script>"));
        assert!(cx.has_text("nested"));
        assert!(cx.has_text("true"));
        assert!(cx.has_text("[]"));
        cx.simulate_click("payload-raw-result-3");
        cx.run_until_parked();
        assert!(cx.has_text(raw));
        let snapshot = cx.snapshot().unwrap();
        cx.simulate_click("payload-copy");
        cx.run_until_parked();
        assert!(matches!(cx.answers()[..], [(_, "Copied")]));
        assert_eq!(cx.snapshot().unwrap(), snapshot, "a copy is not kept");
        assert_eq!(cx.host().requests::<ClipboardWrite>(), [raw]);
        cx.simulate_focus("payload-close");
        cx.simulate_key_down("payload-close", "escape");
        cx.run_until_parked();
        assert!(cx.find("payload-detail").is_none());
        assert!(cx.find("entry-3").is_some());
        cx.simulate_click("payload-result-3");
        cx.run_until_parked();
        cx.simulate_click("payload-close");
        cx.run_until_parked();
        if touch {
            cx.simulate_back();
        } else {
            cx.simulate_click("thread-back");
        }
        cx.run_until_parked();
        assert!(cx.find("payload-detail").is_none());
        cx.simulate_click("agent-tab-conversations");
        cx.run_until_parked();
        cx.simulate_click("thread-7");
        cx.run_until_parked();
        if let Some(out) = view::testing::screens("HARNESS_PAYLOAD_EXPORT", "payload-screens") {
            cx.simulate_resize(
                if touch { 402. } else { 1280. },
                if touch { 874. } else { 900. },
            );
            cx.run_until_parked();
            cx.simulate_click("payload-result-3");
            cx.run_until_parked();
            std::fs::write(
                out.join(if touch { "phone.json" } else { "desktop.json" }),
                serde_json::to_vec(&cx.whole_frame()).unwrap(),
            )
            .unwrap();
        }
    }
}

#[test]
fn long_payload_and_header_keep_their_full_text_on_both_layouts() {
    let long = "command_without_spaces/".repeat(24);
    let raw = serde_json::json!({"command":long,"text":"line one\nline two","nested":{"path":"/work/project"}}).to_string();
    for touch in [false, true] {
        let mut net = Net::default();
        net.frames
            .iter_mut()
            .find(|(thread, frame)| *thread == 7 && frame.seq == 3)
            .unwrap()
            .1
            .body = Body::Result {
            call: "long_call_id".repeat(20),
            tool: "long_tool_name".repeat(20),
            text: raw.clone(),
            failed: false,
        };
        let (mut cx, _) = seated(net, EDDY);
        cx.simulate_touch(touch);
        cx.simulate_resize(
            if touch { 402. } else { 1280. },
            if touch { 874. } else { 900. },
        );
        cx.run_until_parked();
        for id in ["agent-12", "agent-tab-conversations", "thread-7"] {
            cx.simulate_click(id);
            cx.run_until_parked();
        }
        assert_eq!(
            cx.style("entry-3").size.width,
            view::Styled::style(&mut view::div().w_full()).size.width
        );
        let out = view::testing::screens("HARNESS_PAYLOAD_EXPORT", "payload-screens");
        let name = if touch { "phone" } else { "desktop" };
        if let Some(out) = &out {
            std::fs::write(
                out.join(format!("{name}-long-rows.json")),
                serde_json::to_vec(&cx.whole_frame()).unwrap(),
            )
            .unwrap();
        }
        cx.simulate_click("payload-result-3");
        cx.run_until_parked();
        assert!(cx.has_text(&long));
        assert!(cx.has_text("line one\nline two"));
        if let Some(out) = &out {
            std::fs::write(
                out.join(format!("{name}-long-detail.json")),
                serde_json::to_vec(&cx.whole_frame()).unwrap(),
            )
            .unwrap();
        }
        cx.simulate_click("payload-raw-result-3");
        cx.run_until_parked();
        assert!(cx.has_text(&raw));
    }
}
