//! The markdown reader and writer over pages blocks: each kind, the marks over the words they wrap,
//! sub-lists by their item's indent, mention names, bare links, and what is written reads back.
use super::*;
use crate::{Kind, Marked, Show, Style};

fn names() -> Names {
    Names::from([(18, "eddy".to_owned())])
}

fn kinds(nodes: &[Node]) -> Vec<Kind> {
    nodes.iter().map(|node| node.kind.clone()).collect()
}

fn marked(node: &Node) -> Vec<(&str, Style)> {
    (node.marks.iter())
        .map(|mark| {
            let words = &node.text[mark.start as usize..mark.end as usize];
            (words, mark.style.clone())
        })
        .collect()
}

#[test]
fn each_block_is_read_as_the_kind_it_is_written_as() {
    let source = "# 출처\n\n## Notes\n\nA paragraph\nthat goes on.\n\n- one\n- [x] done\n- [ ] open\n1. first\n\n> said\n\n> [!NOTE]\n> careful\n\n<details open>\n<summary>more</summary>\n\ninside\n\n</details>\n\n```rust\nfn main() {}\n```\n\n---\n\n| a | b |\n|:--|--:|\n| 1 | 2 |\n\n![a cat](https://example.org/cat.png)\n\n<duck://duckpond-725bcad1/files/shared/x>\n\n<div>html</div>\n";
    let nodes = read(source, &names());
    assert_eq!(
        kinds(&nodes),
        [
            Kind::Heading(1),
            Kind::Heading(2),
            Kind::Paragraph,
            Kind::Bullet { indent: 0 },
            Kind::Todo { indent: 0 },
            Kind::Todo { indent: 0 },
            Kind::Numbered {
                indent: 0,
                number: 1
            },
            Kind::Quote,
            Kind::Callout("NOTE".into()),
            Kind::Toggle { open: true },
            Kind::Code {
                lang: "rust".into()
            },
            Kind::Divider,
            Kind::Table {
                aligns: vec![":--".into(), "--:".into()]
            },
            Kind::Image {
                url: "https://example.org/cat.png".into()
            },
            Kind::Embed {
                link: "duck://duckpond-725bcad1/files/shared/x".into(),
                show: Show::Card
            },
            Kind::Raw,
        ]
    );
    assert_eq!(nodes[0].text, "출처");
    assert_eq!(nodes[2].text, "A paragraph\nthat goes on.");
    let checked: Vec<bool> = nodes[3..6].iter().map(|node| node.checked).collect();
    assert_eq!(checked, [false, true, false]);
    assert_eq!(nodes[8].text, "careful");
    assert_eq!(kinds(&nodes[9].children), [Kind::Paragraph]);
    assert_eq!(nodes[10].text, "fn main() {}");
    let table = &nodes[12];
    assert_eq!(kinds(&table.children), [Kind::Row, Kind::Row]);
    let cells: Vec<Vec<&str>> = (table.children.iter())
        .map(|row| row.children.iter().map(|cell| cell.text.as_str()).collect())
        .collect();
    assert_eq!(cells, [["a", "b"], ["1", "2"]]);
    assert_eq!(nodes[13].text, "a cat");
}

#[test]
fn a_titled_link_marks_its_title_and_korean_words_count_in_bytes() {
    let nodes = read(
        "출처: [NSA 권고문](https://www.nsa.gov/a), **굵게** and `code` ~~gone~~ *soft*",
        &Names::new(),
    );
    assert_eq!(nodes[0].text, "출처: NSA 권고문, 굵게 and code gone soft");
    assert_eq!(
        marked(&nodes[0]),
        [
            ("NSA 권고문", Style::Link("https://www.nsa.gov/a".into())),
            ("굵게", Style::Strong),
            ("code", Style::Code),
            ("gone", Style::Strikethrough),
            ("soft", Style::Emphasis),
        ]
    );
}

#[test]
fn a_bare_link_is_linked_to_itself_and_one_inside_a_link_or_code_is_left() {
    let nodes = read(
        "see https://a.example/x. and [https://b.example](https://b.example) or `https://c.example`",
        &Names::new(),
    );
    assert_eq!(
        marked(&nodes[0]),
        [
            (
                "https://a.example/x",
                Style::Link("https://a.example/x".into())
            ),
            ("https://b.example", Style::Link("https://b.example".into())),
            ("https://c.example", Style::Code),
        ]
    );
}

#[test]
fn a_mention_reads_as_the_name_given_and_as_its_number_without_one() {
    let nodes = read("<@18> and <@99>", &names());
    assert_eq!(nodes[0].text, "@eddy and @99");
    assert_eq!(
        marked(&nodes[0]),
        [
            ("@eddy", Style::Mention("<@18>".into())),
            ("@99", Style::Mention("<@99>".into())),
        ]
    );
    assert_eq!(
        mentioned("<@18> `x` <@99> <@x> <@7"),
        [18, 99].into_iter().collect()
    );
}

#[test]
fn a_sub_list_is_one_level_deeper_whether_indented_two_spaces_or_four() {
    let four = read(
        "- top\n    - under\n        - deeper\n- back",
        &Names::new(),
    );
    let two = read("- top\n  - under\n    - deeper\n- back", &Names::new());
    let expected = [
        Kind::Bullet { indent: 0 },
        Kind::Bullet { indent: 1 },
        Kind::Bullet { indent: 2 },
        Kind::Bullet { indent: 0 },
    ];
    assert_eq!(kinds(&four), expected);
    assert_eq!(kinds(&two), expected);
    let words: Vec<&str> = four.iter().map(|node| node.text.as_str()).collect();
    assert_eq!(words, ["top", "under", "deeper", "back"]);
    let numbered = read("1. one\n   - inside\n\n2. two", &Names::new());
    assert_eq!(
        kinds(&numbered),
        [
            Kind::Numbered {
                indent: 0,
                number: 1
            },
            Kind::Bullet { indent: 1 },
            Kind::Numbered {
                indent: 0,
                number: 2
            },
        ]
    );
}

#[test]
fn a_leading_heading_is_a_heading_and_never_the_title() {
    let nodes = read("# Sources\n\ntext", &Names::new());
    assert_eq!(kinds(&nodes), [Kind::Heading(1), Kind::Paragraph]);
}

#[test]
fn what_is_written_reads_back_as_itself() {
    let source = "## 출처\n\n- [NSA 권고문](https://www.nsa.gov/a) and <@18>\n  - **under** it\n- [x] done\n\n> [!WARNING]\n> mind `this`\n\n<details>\n<summary>more</summary>\n\ninside *it*\n\n</details>\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n\n```\ncode\n```\n\n---\n\nA \\*literal\\* star and a_b.";
    let nodes = read(source, &names());
    let written = write(&nodes);
    assert_eq!(read(&written, &names()), nodes);
}

#[test]
fn an_image_reads_back_whatever_brackets_its_name_and_its_address_hold() {
    for name in [
        "image (2).png",
        "[공지] 화면.png",
        "[공지](1).png",
        "1) 표지.png",
        "a) (b.png",
        "a](b).png",
        "back\\slash (.png",
    ] {
        let kind = Kind::Image {
            url: format!("/pages/1/2/{name}"),
        };
        let mut image = Node::empty(kind);
        image.text = name.to_owned();
        let written = write(std::slice::from_ref(&image));
        assert_eq!(read(&written, &names()), [image], "{written}");
    }
    let empty = "![board.jpg]()";
    assert_eq!(write(&read(empty, &names())), empty);
    let two = "![a](x) and ![b](y)";
    assert_eq!(kinds(&read(two, &names())), [Kind::Paragraph]);
}

fn spans(marks: &[(u32, u32, Style)]) -> Vec<Marked> {
    (marks.iter())
        .map(|(start, end, style)| Marked {
            start: *start,
            end: *end,
            style: style.clone(),
        })
        .collect()
}

#[test]
fn nested_and_adjacent_emphasis_read_as_commonmark_does() {
    let none = Names::new();
    assert_eq!(
        read_inline("*a **b** c*", &none),
        (
            "a b c".to_owned(),
            spans(&[(0, 5, Style::Emphasis), (2, 3, Style::Strong)])
        )
    );
    assert_eq!(
        read_inline("**a*b***", &none),
        (
            "ab".to_owned(),
            spans(&[(0, 2, Style::Strong), (1, 2, Style::Emphasis)])
        )
    );
    assert_eq!(
        read_inline("***a* b**", &none),
        (
            "a b".to_owned(),
            spans(&[(0, 1, Style::Emphasis), (0, 3, Style::Strong)])
        )
    );
    assert_eq!(read_inline("snake_case_name", &none).0, "snake_case_name");
    assert_eq!(read_inline("2 * 3 * 4", &none).0, "2 * 3 * 4");
}

#[test]
fn a_bare_link_ends_at_a_space_and_leaves_its_closing_punctuation() {
    let text = "see https://x.y/a, and (duck://p/1). https:// alone";
    let found: Vec<&str> = (bare_links(text).into_iter())
        .map(|link| &text[link])
        .collect();
    assert_eq!(found, ["https://x.y/a", "duck://p/1"]);
}

#[test]
fn an_email_address_is_a_link_behind_words_or_as_it_stands() {
    let source = "a@b.co, https://x.y/c@d.co [here](hong@byeongsu.dev) or *mailto:e@f.co*";
    let (text, marks) = read_inline(source, &names());
    assert_eq!(text, "a@b.co, https://x.y/c@d.co here or mailto:e@f.co");
    let links: Vec<(&str, &str)> = (marks.iter())
        .filter_map(|mark| match &mark.style {
            Style::Link(leads) => Some((
                &text[mark.start as usize..mark.end as usize],
                leads.as_str(),
            )),
            _ => None,
        })
        .collect();
    let expected = [
        ("a@b.co", "mailto:a@b.co"),
        ("https://x.y/c@d.co", "https://x.y/c@d.co"),
        ("here", "mailto:hong@byeongsu.dev"),
        ("mailto:e@f.co", "mailto:e@f.co"),
    ];
    assert_eq!(links, expected);
}

#[test]
fn a_duck_link_leads_as_ducklink_spells_it_whichever_way_it_is_typed() {
    let room = "duck://example-0a1b2c3d/@ducktape-industries/chat/pond";
    let (text, marks) = read_inline(&format!("[here]({room}@3), {room}@3/7)에"), &names());
    assert_eq!(text, format!("here, {room}@3/7)에"));
    let links: Vec<(&str, &Style)> = (marks.iter())
        .map(|mark| (&text[mark.start as usize..mark.end as usize], &mark.style))
        .collect();
    let bare = format!("{room}@3/7");
    let expected = [
        ("here", &Style::Link(format!("{room}%403"))),
        (bare.as_str(), &Style::Link(format!("{room}%403/7"))),
    ];
    assert_eq!(links, expected);
}

#[test]
fn a_list_under_a_to_do_or_a_numbered_item_nests_and_is_written_at_its_parents_content() {
    let source = "- [ ] task\n  - [ ] sub\n10. ten\n    - under ten\n1. a\n   1. b\n      - c";
    let nodes = read(source, &Names::new());
    let expected = [
        Kind::Todo { indent: 0 },
        Kind::Todo { indent: 1 },
        Kind::Numbered {
            indent: 0,
            number: 10,
        },
        Kind::Bullet { indent: 1 },
        Kind::Numbered {
            indent: 0,
            number: 1,
        },
        Kind::Numbered {
            indent: 1,
            number: 1,
        },
        Kind::Bullet { indent: 2 },
    ];
    assert_eq!(kinds(&nodes), expected);
    assert_eq!(write(&nodes), source);
    let two_spaces = read("1. one\n  - under", &Names::new());
    assert_eq!(kinds(&two_spaces)[1], Kind::Bullet { indent: 1 });
}

#[test]
fn a_bare_link_keeps_a_closing_parenthesis_it_opened() {
    let rust = "https://en.wikipedia.org/wiki/Rust_(programming_language)";
    let text = format!("{rust} and (https://x.y/a_(b)).");
    let found: Vec<&str> = (bare_links(&text).into_iter())
        .map(|link| &text[link])
        .collect();
    assert_eq!(found, [rust, "https://x.y/a_(b)"]);
}

#[test]
fn a_sized_table_writes_as_the_table_it_holds_and_reads_back_unsized() {
    let aligns = || vec![":--".to_owned(), "--:".to_owned()];
    let plain = read("| a | b |\n|:--|--:|\n| 1 | 2 |\n", &names());
    let mut sized = plain.clone();
    sized[0].kind = Kind::SizedTable {
        aligns: aligns(),
        widths: vec![800, 1500],
    };
    assert_eq!(write(&sized), write(&plain));
    assert_eq!(
        kinds(&read(&write(&sized), &names())),
        [Kind::Table { aligns: aligns() }]
    );
}
