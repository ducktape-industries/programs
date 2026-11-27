//! A Details block draws its summary alone until the reader opens it and shuts again, and a text
//! file draws as a snippet of its first lines until Show all, in both chat shells.
use super::*;
use crate::attach::Shown;

const SUMMARY: &str = "chat-message-m1-block-1-summary";
const REPORT: &str =
    "Shipped it.\n<details>\n<summary>Why</summary>\nthe folded reason\n</details>";

fn shell(touch: bool) -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = opened();
    cx.simulate_touch(touch);
    if touch {
        cx.simulate_resize(390., 844.);
    }
    (cx, view)
}

#[test]
fn a_details_block_shows_its_summary_until_the_reader_opens_it() {
    for touch in [false, true] {
        let (mut cx, view) = shell(touch);
        cx.update(&view, |chat, _, cx| {
            let mut report = row(1, 7, "");
            report.blocks = conversations::parse_message(REPORT);
            chat.room.as_mut().unwrap().messages = super::ready(vec![report]);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.has_text("Shipped it."), "touch {touch}");
        assert!(cx.has_text("Why"), "touch {touch}");
        assert!(!cx.has_text("the folded reason"), "shut, touch {touch}");
        cx.simulate_click(SUMMARY);
        cx.run_until_parked();
        assert!(cx.has_text("the folded reason"), "open, touch {touch}");
        cx.simulate_click(SUMMARY);
        cx.run_until_parked();
        assert!(
            !cx.has_text("the folded reason"),
            "shut again, touch {touch}"
        );
    }
}

#[test]
fn a_text_file_draws_as_a_snippet_until_show_all() {
    for touch in [false, true] {
        let (mut cx, view) = shell(touch);
        let file = conversations::message::Attachment {
            path: "/chat/general/shared/run.log".into(),
            snapshot: [5; 32],
            name: "run.log".into(),
            size: 62,
            content_type: "text/plain".into(),
        };
        let lines: Vec<String> = (1..=9).map(|line| format!("line {line}")).collect();
        cx.update(&view, |chat, _, cx| {
            let shown = Shown {
                chunks: Some(vec![[9; 32]]),
                picture: None,
                site: false,
                text: Some(lines.join("\n")),
            };
            chat.shown_files
                .insert((file.path.clone(), file.snapshot), shown);
            let mut posted = row(1, 7, "");
            posted.blocks = vec![conversations::Block::Attachment(file.clone())];
            chat.room.as_mut().unwrap().messages = super::ready(vec![posted]);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.has_text("run.log"), "touch {touch}");
        assert!(cx.has_text("Show all 9 lines"), "touch {touch}");
        cx.simulate_click("chat-message-m1-block-0/toggle");
        cx.run_until_parked();
        assert!(cx.has_text("Show less"), "touch {touch}");
    }
}
