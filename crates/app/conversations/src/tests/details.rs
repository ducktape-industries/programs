//! A fold: its summary drawn first and the blocks under it read as the message says them.
use crate::mentions::{Typed, typed_names};
use crate::{Block, Mark, Span, every_block, parse_message, plain_text, tags};

fn bold(text: &str) -> Span {
    Span {
        text: text.into(),
        marks: vec![Mark::Bold],
    }
}

#[test]
fn details_lines_fold_what_they_hold_under_their_summary() {
    let text = "Shipped.\n<details>\n<summary>Why **it** works</summary>\n- one\n```\n</details>\n```\n</details>\nafter";
    let blocks = parse_message(text);
    assert_eq!(blocks.len(), 3, "{blocks:?}");
    assert_eq!(blocks[0], Block::paragraph("Shipped."));
    let folded = vec![
        Block::paragraph("- one"),
        Block::Code {
            lang: None,
            text: "</details>".into(),
        },
    ];
    let summary = vec![Span::plain("Why "), bold("it"), Span::plain(" works")];
    let details = Block::Details {
        summary,
        blocks: folded,
    };
    assert_eq!(blocks[1], details);
    assert_eq!(blocks[2], Block::paragraph("after"));
}

#[test]
fn a_summary_may_share_the_opening_line_and_folds_nest_or_run_to_the_end() {
    let blocks =
        parse_message("<details><summary>Outer</summary>\n<details>\ninner\n</details>\nlast");
    let inner = Block::Details {
        summary: Vec::new(),
        blocks: vec![Block::paragraph("inner")],
    };
    let outer = Block::Details {
        summary: vec![Span::plain("Outer")],
        blocks: vec![inner, Block::paragraph("last")],
    };
    assert_eq!(blocks, [outer]);
    assert_eq!(
        parse_message("<detailsx>"),
        [Block::paragraph("<detailsx>")]
    );
}

#[test]
fn a_fold_may_open_and_close_on_the_lines_its_text_shares() {
    let one_line = parse_message("<details><summary>S</summary>D</details>\nafter");
    let shut = Block::Details {
        summary: vec![Span::plain("S")],
        blocks: vec![Block::paragraph("D")],
    };
    assert_eq!(one_line, [shut, Block::paragraph("after")]);
    let shared = parse_message("<details>\n<summary>S</summary> D\nE</details>\nafter");
    let folded = Block::Details {
        summary: vec![Span::plain("S")],
        blocks: vec![Block::paragraph("D"), Block::paragraph("E")],
    };
    assert_eq!(shared, [folded, Block::paragraph("after")]);
}

#[test]
fn what_a_fold_holds_is_read_as_the_message_says_it() {
    let blocks = parse_message(
        "Done #ship\n<details>\n<summary>for <@7></summary>\nask <@9> #why @ada\n</details>",
    );
    assert_eq!(
        plain_text(&blocks),
        "Done #ship for <@7> ask <@9> #why @ada"
    );
    assert_eq!(tags(&blocks), ["ship", "why"]);
    let mentioned: Vec<u64> = crate::attributed::mentioned(&blocks).collect();
    assert_eq!(mentioned, [7, 9]);
    assert!(typed_names(&blocks).contains(&Typed::Local("ada".into())));
    assert_eq!(every_block(&blocks).count(), 3);
}

#[test]
fn a_citation_in_a_fold_counts_in_reading_order_and_its_sources_stay_last() {
    let blocks = parse_message("A[^a]\n<details>\nB[^b]\n</details>");
    let Some(Block::Citations(used)) = blocks.last() else {
        panic!("{blocks:?}");
    };
    let references: Vec<&str> = used.iter().map(|used| used.reference.as_str()).collect();
    assert_eq!(references, ["a", "b"]);
    assert_eq!(blocks[1].folded()[0].spans()[1].text, "[2]");
}

#[test]
fn a_fold_is_the_eighth_wire_block_and_round_trips() {
    let fold = Block::Details {
        summary: vec![Span::plain("s")],
        blocks: vec![Block::Divider],
    };
    let bytes = borsh::to_vec(&fold).unwrap();
    assert_eq!(bytes[0], 7);
    assert_eq!(borsh::from_slice::<Block>(&bytes).unwrap(), fold);
}
