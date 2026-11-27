//! A forge link to lines of a file at a commit draws as a card over the lines forge reads there,
//! three of them until Show all, in both chat shells, every card of a screen in one batch.
use super::*;

const COMMIT: &str = "26607f522099476177a45a8058a93108fba5a84d";

fn answered(cx: &mut TestAppContext) {
    cx.host().handle::<Ask<forge::Forge>>(|query| {
        let forge::Query::Lines { reads, .. } = query else {
            panic!("lines")
        };
        let items = reads
            .into_iter()
            .map(|read| {
                assert_eq!((read.repo.as_str(), read.at.as_str()), ("programs", COMMIT));
                let lines = forge::FileLines {
                    blob: "0".repeat(40),
                    content: forge::Content::Text,
                    total: 20,
                    first: read.first,
                    lines: (read.first..=read.last)
                        .map(|line| format!("let line_{line} = {line};"))
                        .collect(),
                };
                (read, Some(lines))
            })
            .collect();
        Ok(forge::Reply::Lines {
            height: 1,
            page: forge::PageResponse {
                height: 1,
                items,
                next: None,
            },
        })
    });
}

#[test]
fn a_code_link_draws_its_lines_three_until_show_all() {
    for touch in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        answered(&mut cx);
        let link = format!("duck://testnet-0a1b2c3d/forge/programs/blob/{COMMIT}/src/lib.rs/L4-L8");
        let other = format!("duck://testnet-0a1b2c3d/forge/programs/blob/{COMMIT}/src/main.rs/L1");
        cx.update(&view, |chat, _, cx| {
            let mut message = row(1, 7, &link);
            message.blocks = conversations::parse_message(&link);
            let mut second = row(2, 7, &other);
            second.blocks = conversations::parse_message(&other);
            chat.room.as_mut().unwrap().messages = super::ready(vec![message, second]);
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(
            cx.host().requests::<Ask<forge::Forge>>().len(),
            1,
            "one batch for the screen"
        );
        let shows =
            |cx: &TestAppContext, text: &str| cx.texts().iter().any(|seen| seen.contains(text));
        assert!(
            shows(&cx, "src/lib.rs · L4–L8 · programs"),
            "{:?}",
            cx.texts()
        );
        assert!(shows(&cx, "src/main.rs · L1 · programs"));
        assert!(shows(&cx, "let line_6 = 6;"));
        assert!(!shows(&cx, "let line_7 = 7;"), "shut at three lines");
        cx.simulate_click("chat-message-m1-block-0-code-0-more");
        cx.run_until_parked();
        assert!(shows(&cx, "let line_8 = 8;"));
    }
}
