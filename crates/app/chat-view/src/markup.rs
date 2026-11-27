//! What a message's blocks draw as: chat's own, a gallery, a page, or the table or heading
//! `conversations::document` reads out of the paragraphs that spell one (a mention in it pressing through
//! to its account).
use std::rc::Rc;

use chat::Principal;
use conversations::document::{self, Mentions};
use conversations::message::Attachment;
use conversations::view::Names;
use conversations::{Block, Mark};
use markdown::OnLink;
use view::prelude::*;

use crate::Chat;

// What a message's blocks draw as, from the block each opens at: one of
// chat's own, or a markdown block read out of one or more paragraphs.
pub(crate) enum Piece<'a> {
    Chat(&'a Block),
    Gallery(Vec<&'a Attachment>),
    Markdown(markdown::Block),
    Artifact(String),
    Site(String),
    Linked(String, usize),
    Code(String, forge::CodeLink, usize),
    Canvas(String, usize),
    Spec(&'a str),
}

impl Piece<'_> {
    pub(crate) fn folds(&self, chat: &Chat) -> bool {
        match self {
            Piece::Chat(Block::Attachment(_) | Block::Details { .. }) => false,
            Piece::Chat(Block::Quote(spans)) => chat.quoted("", spans).is_none(),
            Piece::Chat(_) | Piece::Markdown(_) => true,
            Piece::Gallery(_)
            | Piece::Artifact(_)
            | Piece::Site(_)
            | Piece::Linked(..)
            | Piece::Code(..)
            | Piece::Canvas(..)
            | Piece::Spec(_) => false,
        }
    }

    pub(crate) fn id(&self, key: &str, index: usize) -> String {
        match self {
            Piece::Gallery(_) => format!("{key}-gallery"),
            Piece::Site(_) => format!("{key}-block-{index}-page"),
            Piece::Linked(_, n) => format!("{key}-block-{index}-link-{n}"),
            Piece::Code(_, _, n) => format!("{key}-block-{index}-code-{n}"),
            Piece::Canvas(_, n) => format!("{key}-block-{index}-canvas-{n}"),
            Piece::Chat(_) | Piece::Artifact(_) | Piece::Spec(_) | Piece::Markdown(_) => {
                format!("{key}-block-{index}")
            }
        }
    }
}

pub(crate) fn nested(id: &str, depth: usize, drawn: AnyElement) -> AnyElement {
    if depth == 0 {
        return drawn;
    }
    div()
        .id(format!("{id}-nested"))
        .flex()
        .children((0..depth).map(|_| div().w(markdown::NESTED_LIST_STEP).flex_none()))
        .child(div().flex_1().min_w(px(0.)).child(drawn))
        .into_any_element()
}

pub(crate) fn pieces<'a>(
    blocks: &'a [Block],
    names: &Names,
    chain: &str,
    author: Option<&Principal>,
    sites: &dyn Fn(&Attachment) -> bool,
) -> Vec<(usize, Piece<'a>)> {
    let pages = !matches!(author, Some(Principal::Account(number)) if chat::is_foreign(*number));
    let images: Vec<_> = blocks
        .iter()
        .filter_map(|block| match block {
            Block::Attachment(file) if file.content_type.starts_with("image/") => Some(file),
            _ => None,
        })
        .collect();
    let grouped = images.len() > 1;
    let mut gallery_drawn = false;
    let mut out = Vec::new();
    let mut at = 0;
    while at < blocks.len() {
        let image = matches!(&blocks[at], Block::Attachment(file) if file.content_type.starts_with("image/"));
        let in_gallery = grouped && image;
        if in_gallery {
            if !gallery_drawn {
                out.push((at, Piece::Gallery(images.clone())));
                gallery_drawn = true;
            }
            at += 1;
            continue;
        }
        let table = document::table(&blocks[at..], names, Mentions::PressThroughToAccount);
        if let Some((rows, taken)) = table {
            out.push((at, Piece::Markdown(markdown::Block::Table(rows))));
            at += taken;
            continue;
        }
        let heading = document::heading(&blocks[at], names, Mentions::PressThroughToAccount);
        let piece = match heading {
            Some((level, text)) => Piece::Markdown(markdown::Block::Heading(level, text)),
            None => match lone_code_link(&blocks[at], chain).filter(|_| pages) {
                Some((url, link)) => Piece::Code(url, link, 0),
                None => match lone_canvas(&blocks[at], chain).filter(|_| pages) {
                    Some(url) => Piece::Canvas(url, 0),
                    None => match artifact(&blocks[at], chain).filter(|_| pages) {
                        Some(link) => Piece::Artifact(link),
                        None => match spec_source(&blocks[at]) {
                            Some(source) => Piece::Spec(source),
                            None => Piece::Chat(&blocks[at]),
                        },
                    },
                },
            },
        };
        let whole = matches!(
            piece,
            Piece::Artifact(_) | Piece::Code(..) | Piece::Canvas(..)
        );
        out.push((at, piece));
        if pages && !whole {
            let linked = linked_pages(&blocks[at], chain).into_iter().enumerate();
            out.extend(linked.map(|(n, link)| (at, Piece::Linked(link, n))));
            let code = code_links(&blocks[at], chain).into_iter().enumerate();
            out.extend(code.map(|(n, (url, link))| (at, Piece::Code(url, link, n))));
            let canvases = canvas_links(&blocks[at], chain).into_iter().enumerate();
            out.extend(canvases.map(|(n, url)| (at, Piece::Canvas(url, n + 1))));
        }
        let site = site_page(&blocks[at], chain, sites).filter(|_| pages);
        out.extend(site.map(|link| (at, Piece::Site(link))));
        at += 1;
    }
    out
}

// A press on a link or a mention in a markdown block, opened as one in a
// paragraph is (`message::drawn_line`).
pub(crate) fn opens(cx: &mut Context<Chat>) -> OnLink {
    Rc::new(cx.listener(|chat, target: &String, _, cx| {
        cx.notify();
        chat.press_link(target.clone(), cx);
    }))
}

fn artifact(block: &Block, chain: &str) -> Option<String> {
    let spans = match block {
        Block::Paragraph(spans) => spans,
        Block::Attachment(file) if file.path.rsplit('/').next().is_some_and(names_a_page) => {
            return crate::links::file_link(chain, &file.path);
        }
        _ => return None,
    };
    page_link(lone_link(spans)?, chain)
}

fn lone_canvas(block: &Block, chain: &str) -> Option<String> {
    match block {
        Block::Paragraph(spans) => canvas_link(lone_link(spans)?, chain),
        Block::Attachment(file) if names_a_canvas(&file.path) => {
            crate::links::file_link(chain, &file.path)
        }
        _ => None,
    }
}

pub(crate) fn canvases(block: &Block, chain: &str) -> Vec<String> {
    match block {
        Block::Attachment(_) => lone_canvas(block, chain).into_iter().collect(),
        _ => canvas_links(block, chain),
    }
}

fn canvas_links(block: &Block, chain: &str) -> Vec<String> {
    let Block::Paragraph(spans) = block else {
        return Vec::new();
    };
    let mut found: Vec<String> = Vec::new();
    for mark in spans.iter().flat_map(|span| &span.marks) {
        if let Mark::Link(target) = mark
            && let Some(url) = canvas_link(target, chain)
            && !found.contains(&url)
        {
            found.push(url);
        }
    }
    found
}

fn canvas_link(url: &str, chain: &str) -> Option<String> {
    let link = ducklink::Link::parse(url).ok()?;
    let here = chain.parse::<ducklink::ChainId>().ok()? == link.chain;
    let named = link.tail.last().is_some_and(|name| names_a_canvas(name));
    (here && link.program == ::files::PROGRAM && named).then(|| url.to_owned())
}

fn names_a_canvas(name: &str) -> bool {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension);
    extension == Some(canvas_files::EXTENSION)
}

pub(crate) fn canvas_path(url: &str) -> Option<String> {
    let link = ducklink::Link::parse(url).ok()?;
    Some(format!("/{}", link.tail.join("/")))
}

fn lone_link(spans: &[conversations::Span]) -> Option<&String> {
    let mut url = None;
    for span in spans {
        let link = span.marks.iter().find_map(|mark| match mark {
            Mark::Link(target) => Some(target),
            _ => None,
        });
        match link {
            Some(link) if url.is_none_or(|url| url == link) => url = Some(link),
            Some(_) => return None,
            None if span.text.trim().is_empty() => {}
            None => return None,
        }
    }
    url
}

fn lone_code_link(block: &Block, chain: &str) -> Option<(String, forge::CodeLink)> {
    let Block::Paragraph(spans) = block else {
        return None;
    };
    let url = lone_link(spans)?;
    Some((url.clone(), code_link(url, chain)?))
}

pub(crate) fn code_links(block: &Block, chain: &str) -> Vec<(String, forge::CodeLink)> {
    let Block::Paragraph(spans) = block else {
        return Vec::new();
    };
    let mut found: Vec<(String, forge::CodeLink)> = Vec::new();
    let targets = spans
        .iter()
        .flat_map(|span| &span.marks)
        .filter_map(|mark| match mark {
            Mark::Link(target) => Some(target),
            _ => None,
        });
    for target in targets {
        let seen = found.iter().any(|(url, _)| url == target);
        let link = code_link(target, chain).filter(|_| !seen);
        found.extend(link.map(|link| (target.clone(), link)));
    }
    found
}

fn code_link(url: &str, chain: &str) -> Option<forge::CodeLink> {
    let link = ducklink::Link::parse(url).ok()?;
    let on_this_chain = chain.parse::<ducklink::ChainId>().ok()? == link.chain;
    let to_forge = link.program == forge::PROGRAM;
    match on_this_chain && to_forge {
        true => forge::code_link(&link.tail),
        false => None,
    }
}

fn linked_pages(block: &Block, chain: &str) -> Vec<String> {
    let Block::Paragraph(spans) = block else {
        return Vec::new();
    };
    let mut pages: Vec<String> = Vec::new();
    for span in spans {
        for mark in &span.marks {
            if let Mark::Link(target) = mark
                && let Some(link) = page_link(target, chain)
                && !pages.contains(&link)
            {
                pages.push(link);
            }
        }
    }
    pages
}

fn page_link(url: &str, chain: &str) -> Option<String> {
    let link = ducklink::Link::parse(url).ok()?;
    if chain.parse::<ducklink::ChainId>().ok()? != link.chain {
        return None;
    }
    let page = match (link.program.as_str(), link.tail.as_slice()) {
        (::files::PROGRAM, [.., name]) => names_a_page(name),
        ("blobs", [hex]) => hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()),
        _ => false,
    };
    page.then(|| url.to_owned())
}

fn spec_source(block: &Block) -> Option<&str> {
    match block {
        Block::Code {
            lang: Some(lang),
            text,
        } if json_render::is_spec_fence(lang) => Some(text),
        _ => None,
    }
}

fn site_page(block: &Block, chain: &str, sites: &dyn Fn(&Attachment) -> bool) -> Option<String> {
    let Block::Attachment(file) = block else {
        return None;
    };
    sites(file)
        .then(|| crate::links::file_link(chain, &format!("{}/index.html", file.path)))
        .flatten()
}

fn names_a_page(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".html") || name.ends_with(".htm")
}

#[cfg(test)]
mod tests {
    use super::*;
    use conversations::Span;
    use markdown::{Marks, Text};

    fn plain(text: &str) -> Block {
        Block::paragraph(text)
    }

    fn cells(row: &[Text]) -> Vec<&str> {
        row.iter().map(|cell| cell.text.as_str()).collect()
    }

    // j-131 message 15's blocks as chat keeps them: one paragraph per typed
    // line, the `total` cell's word bold.
    fn j131_message_15() -> Vec<Block> {
        let total = Block::Paragraph(vec![
            Span::plain("| "),
            Span {
                text: "total".into(),
                marks: vec![Mark::Bold],
            },
            Span::plain(" (phys_footprint, matches Activity Monitor) | 104.8 | 151.3 | +46.5 |"),
        ]);
        vec![
            plain("Here is the first macOS table."),
            plain("| footprint share (MiB) | idle | chat + 5 rooms | Δ |"),
            plain("|---|---|---|---|"),
            total,
            plain("| heap, dirty pages of the malloc regions | 30.9 | 60.6 | +29.7 |"),
            plain("| ↳ of which the allocator says is in use | 24.3 | 35.7 | +11.4 |"),
            plain("| GPU (OS regions: IOAccelerator + IOSurface), dirty | 54.0 | 63.5 | +9.5 |"),
            plain("| untagged anonymous (wasm memory), dirty | 1.4 | 8.4 | +7.0 |"),
            plain("| ↳ chat/1 view, linear memory resident | — | 7.2 | |"),
            plain("| notifiers | 0.5 | 0.5 | |"),
            plain("| pictures + rasters | 0.0 | 0.8 | |"),
            plain("Not in the footprint:"),
            plain("- compiled view code: 104 MiB of clean mapped pages"),
        ]
    }

    #[test]
    fn a_posted_table_reads_as_one_table_its_marks_kept() {
        let blocks = j131_message_15();
        let pieces = pieces(&blocks, &Names::empty(), "", None, &|_| false);
        let opens: Vec<usize> = pieces.iter().map(|(at, _)| *at).collect();
        assert_eq!(opens, [0, 1, 11, 12], "the table takes blocks 1 to 10");
        let (_, Piece::Markdown(markdown::Block::Table(rows))) = &pieces[1] else {
            panic!("block 1 opens a table");
        };
        assert_eq!(rows.len(), 9, "the header and 8 rows, the separator gone");
        assert!(rows.iter().all(|row| row.len() == 4));
        assert_eq!(
            cells(&rows[0]),
            ["footprint share (MiB)", "idle", "chat + 5 rooms", "Δ"]
        );
        assert_eq!(
            cells(&rows[1]),
            [
                "total (phys_footprint, matches Activity Monitor)",
                "104.8",
                "151.3",
                "+46.5"
            ]
        );
        let bold = Marks {
            bold: true,
            ..Marks::default()
        };
        assert_eq!(rows[1][0].runs, vec![(0..5, bold)]);
        assert_eq!(
            cells(&rows[6]),
            ["↳ chat/1 view, linear memory resident", "—", "7.2", ""]
        );
        assert!(matches!(pieces[2].1, Piece::Chat(Block::Paragraph(_))));
        assert!(matches!(pieces[3].1, Piece::Chat(Block::Paragraph(_))));
    }

    #[test]
    fn a_canvas_link_draws_as_a_card_alone_or_under_its_sentence() {
        let chain = "duckpond-725bcad1";
        let plan = "duck://duckpond-725bcad1/files/shared/grida/plan.grida";
        let linked = |url: &str| Span {
            text: url.into(),
            marks: vec![Mark::Link(url.into())],
        };
        let sentence = Block::Paragraph(vec![
            Span::plain("See "),
            linked(plan),
            Span::plain(" and "),
            linked(plan),
            Span::plain("."),
        ]);
        let alone = Block::Paragraph(vec![linked(plan)]);
        let blocks = vec![sentence, alone];
        let pieces = pieces(&blocks, &Names::empty(), chain, None, &|_| false);
        let drawn: Vec<(usize, Option<(&str, usize)>)> = pieces
            .iter()
            .map(|(at, piece)| match piece {
                Piece::Canvas(url, n) => (*at, Some((url.as_str(), *n))),
                _ => (*at, None),
            })
            .collect();
        assert_eq!(
            drawn,
            [(0, None), (0, Some((plan, 1))), (1, Some((plan, 0)))]
        );
        assert_eq!(canvases(&blocks[0], chain), [plan]);
        assert_eq!(
            canvas_path(plan).as_deref(),
            Some("/shared/grida/plan.grida")
        );
        let json = Block::Paragraph(vec![linked(
            "duck://duckpond-725bcad1/files/shared/grida/plan.json",
        )]);
        assert!(canvases(&json, chain).is_empty());
        let elsewhere = Block::Paragraph(vec![linked("duck://dognet-b5b6ea90/files/a.grida")]);
        assert!(canvases(&elsewhere, chain).is_empty());
    }

    #[test]
    fn a_page_linked_inside_a_sentence_draws_under_its_paragraph() {
        let chain = "duckpond-725bcad1";
        let board = "duck://duckpond-725bcad1/files/shared/design/telegram.html";
        let linked = |url: &str| Span {
            text: url.into(),
            marks: vec![Mark::Link(url.into())],
        };
        let sentence = Block::Paragraph(vec![
            Span::plain("The proposal is "),
            linked(board),
            Span::plain(", beside "),
            linked(board),
            Span::plain(" and "),
            linked("duck://duckpond-725bcad1/files/shared/notes.md"),
            Span::plain("."),
        ]);
        let alone = Block::Paragraph(vec![linked(board)]);
        let blocks = vec![sentence, alone];
        let pieces = pieces(&blocks, &Names::empty(), chain, None, &|_| false);
        assert_eq!(
            pieces.len(),
            3,
            "the sentence, its page once, the lone link"
        );
        assert!(matches!(pieces[0], (0, Piece::Chat(Block::Paragraph(_)))));
        let (0, Piece::Linked(link, 0)) = &pieces[1] else {
            panic!("the sentence's page under it");
        };
        assert_eq!(link, board);
        assert!(
            matches!(&pieces[2], (1, Piece::Artifact(link)) if link == board),
            "a link alone on its line is still the page in its place"
        );
        let foreign = Principal::Account(chat::FOREIGN | 18);
        let pieces = super::pieces(
            &blocks[..1],
            &Names::empty(),
            chain,
            Some(&foreign),
            &|_| false,
        );
        assert_eq!(pieces.len(), 1, "another network's sentence draws no page");
    }

    #[test]
    fn a_code_link_is_a_card_in_its_place_alone_and_under_its_sentence() {
        let chain = "duckpond-725bcad1";
        let code = "duck://duckpond-725bcad1/forge/programs/blob/26607f522099476177a45a8058a93108fba5a84d/src/lib.rs/L3-L9";
        let linked = |url: &str| Span {
            text: url.into(),
            marks: vec![Mark::Link(url.into())],
        };
        let sentence = Block::Paragraph(vec![
            Span::plain("See "),
            linked(code),
            Span::plain(" and "),
            linked(code),
            Span::plain("."),
        ]);
        let alone = Block::Paragraph(vec![linked(code)]);
        let elsewhere = Block::paragraph(
            "duck://duckpond-725bcad2/forge/programs/blob/26607f522099476177a45a8058a93108fba5a84d/src/lib.rs/L3",
        );
        let blocks = vec![sentence, alone, elsewhere];
        let pieces = pieces(&blocks, &Names::empty(), chain, None, &|_| false);
        assert_eq!(
            pieces.len(),
            4,
            "the sentence, its card once, the lone card, the other chain's line"
        );
        assert!(matches!(pieces[0], (0, Piece::Chat(Block::Paragraph(_)))));
        let (0, Piece::Code(url, link, 0)) = &pieces[1] else {
            panic!("the sentence's card under it");
        };
        assert_eq!((url.as_str(), link.first, link.last), (code, 3, 9));
        let (1, Piece::Code(url, _, 0)) = &pieces[2] else {
            panic!("the lone link's card in its place");
        };
        assert_eq!(url, code);
        assert!(matches!(pieces[3], (2, Piece::Chat(Block::Paragraph(_)))));
    }

    #[test]
    fn pipes_without_a_separator_under_them_stay_paragraphs() {
        let blocks = vec![plain("| a | b |"), plain("| 1 | 2 |"), plain("|---|")];
        let pieces = pieces(&blocks, &Names::empty(), "", None, &|_| false);
        assert_eq!(pieces.len(), 3);
        assert!(
            pieces
                .iter()
                .all(|(_, piece)| matches!(piece, Piece::Chat(_)))
        );
    }

    #[test]
    fn an_escaped_pipe_stays_in_its_cell_and_a_short_row_is_padded() {
        let blocks = vec![plain("| a \\| b | c |"), plain("|:--|--:|"), plain("| 1")];
        let pieces = pieces(&blocks, &Names::empty(), "", None, &|_| false);
        let [(_, Piece::Markdown(markdown::Block::Table(rows)))] = &pieces[..] else {
            panic!("one table");
        };
        assert_eq!(cells(&rows[0]), ["a | b", "c"]);
        assert_eq!(cells(&rows[1]), ["1", ""]);
    }

    #[test]
    fn a_hash_and_a_space_opens_a_heading_and_a_room_name_does_not() {
        let blocks = vec![
            plain("## Results"),
            plain("#general"),
            plain("####### seven"),
            plain("#"),
        ];
        let pieces = pieces(&blocks, &Names::empty(), "", None, &|_| false);
        let (_, Piece::Markdown(markdown::Block::Heading(2, text))) = &pieces[0] else {
            panic!("a level-2 heading");
        };
        assert_eq!(text.text, "Results");
        assert!(
            pieces[1..]
                .iter()
                .all(|(_, piece)| matches!(piece, Piece::Chat(_)))
        );
    }

    #[test]
    fn a_mention_in_a_cell_is_its_name_and_presses_through_to_its_account() {
        let blocks = vec![
            Block::Paragraph(vec![
                Span::plain("| "),
                Span {
                    text: "<@8>".into(),
                    marks: vec![Mark::Mention(Principal::Account(8))],
                },
                Span::plain(" |"),
            ]),
            plain("|---|"),
        ];
        let pieces = pieces(&blocks, &Names::empty(), "", None, &|_| false);
        let [(_, Piece::Markdown(markdown::Block::Table(rows)))] = &pieces[..] else {
            panic!("one table");
        };
        let cell = &rows[0][0];
        assert_eq!(cell.text, Names::empty().mention(&Principal::Account(8)));
        assert_eq!(cell.runs[0].1.link.as_deref(), Some("8"));
    }
}
