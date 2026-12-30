use super::*;
use crate::{BlobId, Principal, Stop, Usage, Wire};

fn frame(seq: u64, body: Body) -> Frame {
    Frame {
        seq,
        height: seq,
        time: seq,
        body,
    }
}

fn post(seq: u64, bytes: usize) -> Frame {
    frame(
        seq,
        Body::Post {
            author: Principal::Account(18),
            text: "p".repeat(bytes),
        },
    )
}

fn result(seq: u64, tool: &str, bytes: usize) -> Frame {
    frame(
        seq,
        Body::Result {
            call: format!("c{seq}"),
            tool: tool.into(),
            text: "r".repeat(bytes),
            failed: false,
        },
    )
}

fn turn(seq: u64, prompt: u64, output: u64, said: Vec<Said>) -> Frame {
    frame(
        seq,
        Body::Turn {
            model: "m".into(),
            config: BlobId::Sha256([0; 32]),
            said,
            stop: Stop::EndTurn,
            usage: Usage {
                input: prompt / 2,
                output,
                cache_read: prompt - prompt / 2,
                cache_write: 0,
            },
        },
    )
}

fn text(bytes: usize) -> Vec<Said> {
    vec![Said::Text("t".repeat(bytes))]
}

fn kind(report: &ContextReport, kind: ContextKind) -> (u64, u64) {
    report
        .kinds
        .iter()
        .find(|share| share.kind == kind)
        .map_or((0, 0), |share| (share.tokens, share.frames))
}

#[test]
fn each_call_s_growth_goes_to_the_turn_before_it_and_the_frames_that_arrived_since() {
    let frames = vec![
        post(1, 400),
        turn(2, 1100, 50, text(200)),
        result(3, "files_read", 800),
        turn(4, 1350, 30, text(120)),
    ];
    let report = attribute(1, frames, Counts::ACall, Some(1380), 2);
    assert_eq!((report.from, report.through, report.calls), (1, 4, 2));
    assert_eq!((report.measured, report.start), (1380, 1000));
    assert_eq!((report.unsent, report.other), (0, 0));
    assert_eq!(kind(&report, ContextKind::Post), (100, 1));
    assert_eq!(kind(&report, ContextKind::Reply), (80, 2));
    assert_eq!(kind(&report, ContextKind::Result), (200, 1));
    assert_eq!(
        report.tools,
        [ToolShare {
            tool: "files_read".into(),
            tokens: 200,
            frames: 1
        }]
    );
    let largest: Vec<(u64, u64)> = report
        .largest
        .iter()
        .map(|frame| (frame.seq, frame.tokens))
        .collect();
    assert_eq!(largest, [(3, 200), (1, 100)]);
}

#[test]
fn a_turn_splits_its_output_among_its_thinking_and_calls_and_later_frames_are_estimated() {
    let said = vec![
        Said::Thinking {
            text: "h".repeat(100),
            signature: "s".into(),
        },
        Said::ToolUse {
            id: "c1".into(),
            name: "files_read".into(),
            input: "i".repeat(290),
        },
    ];
    let frames = vec![turn(1, 1000, 100, said), result(2, "files_read", 400)];
    let report = attribute(1, frames, Counts::ACall, Some(1100), 10);
    assert_eq!(
        (report.measured, report.start, report.unsent),
        (1100, 1000, 100)
    );
    assert_eq!(report.other, 0);
    assert_eq!(kind(&report, ContextKind::Thinking), (25, 1));
    assert_eq!(kind(&report, ContextKind::Call), (75, 1));
    assert_eq!(kind(&report, ContextKind::Result), (100, 1));
    assert_eq!(
        report.tools,
        [ToolShare {
            tool: "files_read".into(),
            tokens: 175,
            frames: 2
        }]
    );
    assert_eq!(
        report.largest,
        [
            FrameShare {
                seq: 1,
                kind: ContextKind::Call,
                tool: Some("files_read".into()),
                tokens: 100
            },
            FrameShare {
                seq: 2,
                kind: ContextKind::Result,
                tool: Some("files_read".into()),
                tokens: 100
            },
        ]
    );
}

#[test]
fn the_summary_and_the_frames_before_the_first_call_are_estimated_out_of_its_start() {
    let summary = frame(
        7,
        Body::Compaction {
            wire: Wire::AnthropicMessages,
            block: "s".repeat(400),
        },
    );
    let summary_bytes = summary.body.size();
    let frames = vec![summary, post(8, 100), turn(9, 5000, 20, text(80))];
    let report = attribute(5, frames, Counts::ACall, Some(5020), 10);
    let summary_tokens = summary_bytes / 4;
    assert_eq!(kind(&report, ContextKind::Summary), (summary_tokens, 1));
    assert_eq!(kind(&report, ContextKind::Post), (25, 1));
    assert_eq!(report.start, 5000 - summary_tokens - 25);
    assert_eq!((report.from, report.through, report.measured), (5, 9, 5020));
}

#[test]
fn with_no_call_yet_nothing_is_measured_and_notices_take_no_room() {
    let frames = vec![
        post(1, 40),
        frame(
            2,
            Body::Notice {
                text: "n".repeat(50),
            },
        ),
    ];
    let report = attribute(1, frames, Counts::ACall, None, 10);
    assert_eq!(
        (report.calls, report.measured, report.start, report.unsent),
        (0, 0, 0, 0)
    );
    assert_eq!(report.through, 2);
    assert_eq!(
        report.kinds,
        [ContextShare {
            kind: ContextKind::Post,
            tokens: 0,
            frames: 1
        }]
    );
}

fn placed(report: &ContextReport) -> u64 {
    report.start + report.kinds.iter().map(|share| share.tokens).sum::<u64>()
}

#[test]
fn right_after_a_summary_the_measure_before_any_call_is_the_summary_s() {
    let summary = frame(
        3,
        Body::Compaction {
            wire: Wire::AnthropicMessages,
            block: "s".repeat(400),
        },
    );
    let report = attribute(3, vec![summary], Counts::ACall, Some(120), 10);
    assert_eq!((report.calls, report.measured), (0, 120));
    assert_eq!((report.start, report.other), (0, 0));
    assert_eq!(kind(&report, ContextKind::Summary), (120, 1));
    assert_eq!(placed(&report), 120);
}

#[test]
fn a_prompt_that_fell_starts_the_measuring_again_and_what_came_before_is_estimated() {
    let frames = vec![
        turn(1, 1000, 10, text(40)),
        post(2, 100),
        turn(3, 900, 10, text(40)),
    ];
    let report = attribute(1, frames, Counts::ACall, Some(910), 10);
    assert_eq!(kind(&report, ContextKind::Post), (25, 1));
    assert_eq!(kind(&report, ContextKind::Reply), (20, 2));
    assert_eq!((report.measured, report.start, report.other), (910, 865, 0));
    assert_eq!(placed(&report), 910);
}

fn searched(seq: u64, prompt: u64, output: u64, result_bytes: usize) -> Frame {
    let said = vec![
        Said::ServerToolUse {
            id: "s1".into(),
            name: "web_search".into(),
            input: "q".repeat(10),
        },
        Said::ServerToolResult("w".repeat(result_bytes)),
    ];
    turn(seq, prompt, output, said)
}

#[test]
fn a_reply_that_took_several_passes_is_no_measuring_point_and_joins_the_next_growth() {
    let frames = vec![
        turn(1, 1000, 10, text(40)),
        post(2, 200),
        searched(3, 5000, 100, 380),
        post(4, 100),
        turn(5, 1500, 20, text(80)),
    ];
    let report = attribute(1, frames, Counts::ACall, Some(1520), 10);
    assert_eq!(
        (report.calls, report.measured, report.start),
        (3, 1520, 1000)
    );
    assert_eq!(kind(&report, ContextKind::Post), (210, 2));
    assert_eq!(kind(&report, ContextKind::Call), (14, 1));
    assert_eq!(kind(&report, ContextKind::Result), (266, 1));
    assert_eq!(kind(&report, ContextKind::Reply), (30, 2));
    assert_eq!(
        report.tools,
        [ToolShare {
            tool: "web_search".into(),
            tokens: 280,
            frames: 1
        }]
    );
    assert_eq!((report.other, placed(&report)), (0, 1520));
}

#[test]
fn the_last_reply_s_passes_are_closed_by_harness_s_measure_not_its_summed_usage() {
    let frames = vec![
        turn(1, 1000, 10, text(40)),
        post(2, 100),
        searched(3, 9000, 50, 180),
    ];
    let report = attribute(1, frames, Counts::ACall, Some(1300), 10);
    assert_eq!(
        (report.measured, report.start, report.other),
        (1300, 1000, 0)
    );
    assert_eq!(kind(&report, ContextKind::Reply), (10, 1));
    assert_eq!(kind(&report, ContextKind::Post), (96, 1));
    assert_eq!(kind(&report, ContextKind::Call), (19, 1));
    assert_eq!(kind(&report, ContextKind::Result), (175, 1));
    assert_eq!(placed(&report), 1300);
}
