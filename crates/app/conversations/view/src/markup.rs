//! What a message's blocks draw as: chat's own, a gallery, a page, or the table or heading
//! `conversations_contract::document` reads out of the paragraphs that spell one (a mention in it pressing through
//! to its account).
use std::collections::BTreeSet;

use conversations_contract::Principal;
use conversations_contract::document::{self, Mentions};
use conversations_contract::message::Attachment;
use conversations_contract::{Block, Mark, MsgRow, Span};
use markdown::OnLink;
use view::accounts::Names;
use view::file_preview::{Preview, Shows, of_type};
use view::prelude::*;

use crate::Conversation;
use crate::pressed_on::{Holder, held_on_a_link};
use crate::programs::Programs;
use crate::quoting::{QUOTED_SOURCE, Quoted};
use crate::ui::message::Whose;
use crate::ui::pill::Posted;

// What a message's blocks draw as, from the block each opens at: one of
// chat's own, or a markdown block read out of one or more paragraphs.
pub(crate) enum Piece<'a> {
    Conversation(&'a Block),
    Gallery(Vec<&'a Attachment>),
    Markdown(markdown::Block),
    Embed(String, usize),
    Remark(String),
    Quoted(Quoted<'a>),
    Fenced(&'a str, &'a str),
}

/// What a piece is in its message, by which it is set where words take the whole width or stand in a
/// bubble.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// What is told over the words: what wrote them, the steps that led to them.
    Over,
    /// What is said.
    Words,
    /// A table, code or a picture drawn of a fence, set between two rules.
    Figure,
    /// The card of what the words link or quote.
    Thing,
    /// Pictures, recordings and files, each as wide as it is.
    File,
    /// What the message says of itself: that it folds, was edited, is not sent.
    Mark,
}

/// A piece drawn.
pub(crate) struct Drawn {
    pub(crate) folds: bool,
    pub(crate) part: Part,
    pub(crate) piece: AnyElement,
}

impl Drawn {
    pub(crate) fn alone(folds: bool, piece: AnyElement) -> Self {
        Self {
            folds,
            part: Part::Words,
            piece,
        }
    }
}

impl Piece<'_> {
    pub(crate) fn part(&self) -> Part {
        match self {
            Piece::Markdown(markdown::Block::Table(_)) | Piece::Fenced(..) => Part::Figure,
            Piece::Conversation(Block::Code { .. }) => Part::Figure,
            Piece::Conversation(Block::Attachment(_)) | Piece::Gallery(_) => Part::File,
            Piece::Embed(..) | Piece::Remark(_) | Piece::Quoted(_) => Part::Thing,
            Piece::Conversation(_) | Piece::Markdown(_) => Part::Words,
        }
    }

    pub(crate) fn folds(&self) -> bool {
        match self {
            Piece::Conversation(Block::Attachment(_) | Block::Details { .. }) => false,
            Piece::Conversation(_) | Piece::Markdown(_) => true,
            Piece::Gallery(_) | Piece::Embed(..) | Piece::Remark(_) => false,
            Piece::Quoted(_) | Piece::Fenced(..) => false,
        }
    }

    pub(crate) fn drawn_by(&self, card: Option<&Attachment>) -> bool {
        matches!(self, Piece::Conversation(Block::Attachment(file)) if card == Some(file))
    }

    pub(crate) fn id(&self, key: &str, index: usize) -> String {
        match self {
            Piece::Gallery(_) => format!("{key}-gallery"),
            Piece::Embed(_, n) => format!("{key}-block-{index}-embed-{n}"),
            Piece::Remark(_) => format!("{key}-block-{index}-remark"),
            Piece::Conversation(_) | Piece::Quoted(_) | Piece::Fenced(..) | Piece::Markdown(_) => {
                block_key(key, index)
            }
        }
    }
}

pub(crate) fn block_key(key: &str, index: usize) -> String {
    format!("{key}-block-{index}")
}

pub(crate) fn folded_key(key: &str) -> String {
    format!("{key}-folded")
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

pub(crate) fn embeds_links(author: Option<&Principal>, host_draws_embeds: bool) -> bool {
    let foreign = matches!(author, Some(Principal::Account(number)) if conversations_contract::is_foreign(*number));
    host_draws_embeds && !foreign
}

fn pieces_of<'a>(
    chat: &Conversation,
    blocks: &'a [Block],
    author: Option<&Principal>,
) -> Vec<(usize, Piece<'a>)> {
    let names = chat.names();
    let files = chat.files();
    let sites = |file: &Attachment| files.holds_a_site(file);
    let chain = &chat.session.chain_id;
    let shows = files.shows.unwrap_or_default();
    pieces(
        blocks,
        names,
        chain,
        &chat.stored,
        author,
        &sites,
        chat.host_draws_embeds,
        shows,
        files.host_plays_videos,
    )
}

/// Words drawn in a message: its own, those a fold of its holds, or those of another message it
/// draws whole, a comment under the line that tells of it or a message quoted.
pub(crate) struct Words<'a> {
    pub(crate) blocks: &'a [Block],
    /// The other message they are of.
    pub(crate) of: Option<&'a MsgRow>,
    /// The links they draw as cards.
    pub(crate) cards: Vec<String>,
}

/// All the words a message draws, its own first. Whatever is read for what a message shows, and
/// whatever draws it again once that came, goes by these: a message drawn in another has no row here,
/// so nothing else would ask for its files or for what its links are called.
pub(crate) fn words_in<'a>(
    chat: &'a Conversation,
    blocks: &'a [Block],
    author: Option<&'a Principal>,
) -> Vec<Words<'a>> {
    let mut found = vec![(blocks, author, None::<&MsgRow>)];
    let mut words = Vec::new();
    while let Some(&(blocks, author, of)) = found.get(words.len()) {
        let within = of.map_or("", |_| QUOTED_SOURCE);
        let mut cards = Vec::new();
        for (_, piece) in chat.with_their_quotes(within, pieces_of(chat, blocks, author)) {
            let another = match piece {
                Piece::Embed(link, _) => {
                    cards.push(link);
                    None
                }
                Piece::Remark(link) => {
                    let said = chat.message_at(&link);
                    cards.push(link);
                    said
                }
                Piece::Quoted(quoted) => quoted.whole(),
                Piece::Conversation(Block::Details { blocks, .. }) => {
                    found.push((blocks, author, of));
                    None
                }
                _ => None,
            };
            let is_found = |row: &MsgRow| {
                let mut others = found.iter().filter_map(|(_, _, of)| *of);
                others.any(|known| known.message_id == row.message_id)
            };
            if let Some(row) = another.filter(|row| !is_found(row)) {
                found.push((&row.blocks, Some(&row.author), Some(row)));
            }
        }
        words.push(Words { blocks, of, cards });
    }
    words
}

pub(crate) fn shows_a_figure(
    chat: &Conversation,
    key: &str,
    blocks: &[Block],
    author: &Principal,
) -> bool {
    let pieces = pieces_of(chat, blocks, Some(author));
    pieces.iter().any(|(index, piece)| {
        let Piece::Conversation(Block::Details { blocks, .. }) = piece else {
            return piece.part() == Part::Figure;
        };
        let fold = piece.id(key, *index);
        chat.opened(&fold) && shows_a_figure(chat, &folded_key(&fold), blocks, author)
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn pieces<'a>(
    blocks: &'a [Block],
    names: &Names,
    chain: &str,
    stored: &Programs,
    author: Option<&Principal>,
    sites: &dyn Fn(&Attachment) -> bool,
    host_draws_embeds: bool,
    shows: Shows,
    host_plays_videos: bool,
) -> Vec<(usize, Piece<'a>)> {
    let pages = embeds_links(author, host_draws_embeds);
    let images: Vec<_> = blocks
        .iter()
        .filter_map(|block| galleried(block, shows, host_plays_videos))
        .collect();
    let grouped = images.len() > 1;
    let mut gallery_drawn = false;
    let mut out = Vec::new();
    let mut at = 0;
    while at < blocks.len() {
        let in_gallery = grouped && galleried(&blocks[at], shows, host_plays_videos).is_some();
        if in_gallery {
            if !gallery_drawn {
                out.push((at, Piece::Gallery(images.clone())));
                gallery_drawn = true;
            }
            at += 1;
            continue;
        }
        if let Some(link) = remarked(&blocks[at], chain, stored) {
            out.push((at, Piece::Remark(link)));
            at += 1;
            continue;
        }
        if let Some(link) = pages.then(|| linked_notice(&blocks[at], chain)).flatten() {
            out.push((at, Piece::Embed(link, 0)));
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
            None => match fenced_picture(&blocks[at]) {
                Some((lang, text)) => Piece::Fenced(lang, text),
                None => Piece::Conversation(&blocks[at]),
            },
        };
        out.push((at, piece));
        if pages {
            let linked = embedded_links(&blocks[at], chain).into_iter();
            let attached = attached_page(&blocks[at], chain);
            let site = site_page(&blocks[at], chain, sites);
            let embeds = linked.chain(attached).chain(site).enumerate();
            out.extend(embeds.map(|(n, link)| (at, Piece::Embed(link, n))));
        }
        at += 1;
    }
    out
}

fn said_by_their_cards(chat: &Conversation, pieces: &[(usize, Piece<'_>)]) -> BTreeSet<usize> {
    let carded = |block: usize, url: &str| {
        pieces.iter().any(|(at, piece)| {
            let is_its = matches!(piece, Piece::Embed(link, _) if link == url);
            is_its & (*at == block)
        })
    };
    let says_no_more = |block: usize, span: &Span| {
        let [Mark::Link(url)] = &span.marks[..] else {
            return span.text.trim().is_empty();
        };
        chat.says_only_its_link(&span.text, url) & carded(block, url)
    };
    (pieces.iter())
        .filter_map(|(at, piece)| match piece {
            Piece::Conversation(Block::Paragraph(spans)) => {
                let has_a_card = spans.iter().any(|span| !span.marks.is_empty());
                let is_said = spans.iter().all(|span| says_no_more(*at, span));
                (has_a_card & is_said).then_some(*at)
            }
            _ => None,
        })
        .collect()
}

/// A piece that stands in a message, whose it is there and whether it goes on the list over it.
pub(crate) struct Standing<'p, 'a> {
    pub(crate) index: usize,
    pub(crate) piece: Piece<'p>,
    pub(crate) whose: Whose<'a>,
    pub(crate) goes_on_a_list: bool,
}

fn is_a_list_item(piece: &Piece<'_>) -> bool {
    match piece {
        Piece::Conversation(Block::Paragraph(spans)) => {
            conversations_contract::list_item(spans).is_some()
        }
        _ => false,
    }
}

pub(crate) fn standing<'p, 'a>(
    chat: &'p Conversation,
    key: &str,
    blocks: &[Block],
    whose: Whose<'a>,
    pieces: Vec<(usize, Piece<'p>)>,
) -> Vec<Standing<'p, 'a>> {
    let pieces = chat.with_their_quotes(key, pieces);
    let said_twice = match chat.full_width {
        true => said_by_their_cards(chat, &pieces),
        false => BTreeSet::new(),
    };
    let mut over_is_an_item = false;
    (pieces.into_iter())
        .map(|(index, piece)| (index, piece, whose.at(index, blocks)))
        .filter(|(index, piece, whose)| {
            let gives_way = match (whose.newest.is_some(), piece) {
                (true, Piece::Embed(..)) => true,
                (false, Piece::Conversation(_)) => said_twice.contains(index),
                _ => false,
            };
            !gives_way && !piece.drawn_by(whose.carded)
        })
        .map(|(index, piece, whose)| {
            let is_an_item = is_a_list_item(&piece);
            let goes_on_a_list = is_an_item && over_is_an_item;
            over_is_an_item = is_an_item;
            Standing {
                index,
                piece,
                whose,
                goes_on_a_list,
            }
        })
        .collect()
}

pub(crate) fn opens(
    chat: &Conversation,
    menu_of: Option<Holder>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> OnLink {
    let posted = Posted::of(chat, theme);
    let press = cx.listener(|chat, target: &String, _, cx| {
        chat.open_link(target.clone(), cx);
    });
    let opens = OnLink::new(press).drawing(move |target, words| {
        let tag = posted.as_ref()?.tag(target, words)?;
        Some(tag.pill(None))
    });
    match menu_of {
        Some(holder) => opens.holding(held_on_a_link(holder, cx)),
        None => opens,
    }
}

fn attached_page(block: &Block, chain: &str) -> Option<String> {
    match block {
        Block::Attachment(file) if drawn_by_its_view(file) => crate::links::file_link(chain, file),
        _ => None,
    }
}

fn drawn_by_its_view(file: &Attachment) -> bool {
    let page = of_type(&file.content_type, &file.name, Shows::default()) == Preview::Page;
    page || names_a_canvas(&file.name)
}

fn embedded_links(block: &Block, chain: &str) -> Vec<String> {
    let Block::Paragraph(spans) = block else {
        return Vec::new();
    };
    let mut links: Vec<String> = Vec::new();
    let targets = spans
        .iter()
        .flat_map(|span| &span.marks)
        .filter_map(|mark| match mark {
            Mark::Link(target) => Some(target),
            _ => None,
        });
    for target in targets {
        let fresh = !links.contains(target);
        links.extend(embeddable(target, chain).filter(|_| fresh));
    }
    links
}

fn galleried(block: &Block, shows: Shows, host_plays_videos: bool) -> Option<&Attachment> {
    let Block::Attachment(file) = block else {
        return None;
    };
    let picture = of_type(&file.content_type, &file.name, shows) == Preview::Picture;
    let video = crate::attach::plays_video(file, shows, host_plays_videos);
    (picture || video).then_some(file)
}

fn embeddable(url: &str, chain: &str) -> Option<String> {
    let link = ducklink::Link::parse(url).ok()?;
    let on_this_chain = chain.parse::<ducklink::ChainId>().ok()? == link.chain;
    on_this_chain.then(|| url.to_owned())
}

fn linked_notice(block: &Block, chain: &str) -> Option<String> {
    let Block::Notice(notice) = block else {
        return None;
    };
    if !notice.subject.is_empty() {
        return None;
    }
    let link = notice.link.as_deref()?;
    embeddable(&crate::links::notice_link(chain, link)?, chain)
}

pub(crate) fn remarked(block: &Block, chain: &str, stored: &Programs) -> Option<String> {
    let link = linked_notice(block, chain)?;
    let (_, seq) = crate::links::link_target(chain, stored, &link)?;
    (seq != 0).then_some(link)
}

fn names_a_canvas(name: &str) -> bool {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension);
    extension == Some(canvas_files::EXTENSION)
}

fn fenced_picture(block: &Block) -> Option<(&str, &str)> {
    match block {
        Block::Code {
            lang: Some(lang),
            text,
        } if fence_view::draws(lang) => Some((lang, text)),
        _ => None,
    }
}

fn site_page(block: &Block, chain: &str, sites: &dyn Fn(&Attachment) -> bool) -> Option<String> {
    let Block::Attachment(file) = block else {
        return None;
    };
    sites(file)
        .then(|| crate::links::path_link(chain, &format!("{}/index.html", file.path)))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use conversations::Span;
    use markdown::{Marks, Text};

    const NONE: Shows = Shows { svg: false };

    fn pieces<'a>(
        blocks: &'a [Block],
        names: &Names,
        chain: &str,
        author: Option<&Principal>,
        sites: &dyn Fn(&Attachment) -> bool,
        embeds: bool,
        shows: Shows,
    ) -> Vec<(usize, Piece<'a>)> {
        let stored = Programs::testing();
        super::pieces(
            blocks, names, chain, &stored, author, sites, embeds, shows, false,
        )
    }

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
        let pieces = pieces(&blocks, &Names::empty(), "", None, &|_| false, true, NONE);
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
        assert!(matches!(
            pieces[2].1,
            Piece::Conversation(Block::Paragraph(_))
        ));
        assert!(matches!(
            pieces[3].1,
            Piece::Conversation(Block::Paragraph(_))
        ));
    }

    #[test]
    fn every_link_on_this_chain_is_embedded_once_under_its_block() {
        let chain = "duckpond-725bcad1";
        let page = "duck://duckpond-725bcad1/@ducktape-industries/pages/1795800001";
        let code = "duck://duckpond-725bcad1/forge/programs/blob/26607f522099476177a45a8058a93108fba5a84d/src/lib.rs/L3-L9";
        let linked = |url: &str| Span {
            text: url.into(),
            marks: vec![Mark::Link(url.into())],
        };
        let sentence = Block::Paragraph(vec![
            Span::plain("See "),
            linked(page),
            Span::plain(" and "),
            linked(page),
            Span::plain(", beside "),
            linked(code),
            Span::plain("."),
        ]);
        let alone = Block::Paragraph(vec![linked(code)]);
        let elsewhere = Block::Paragraph(vec![linked("duck://dognet-b5b6ea90/files/a.html")]);
        let blocks = vec![sentence, alone, elsewhere];
        let pieces = pieces(
            &blocks,
            &Names::empty(),
            chain,
            None,
            &|_| false,
            true,
            NONE,
        );
        let drawn: Vec<(usize, Option<(&str, usize)>)> = pieces
            .iter()
            .map(|(at, piece)| match piece {
                Piece::Embed(link, n) => (*at, Some((link.as_str(), *n))),
                _ => (*at, None),
            })
            .collect();
        assert_eq!(
            drawn,
            [
                (0, None),
                (0, Some((page, 0))),
                (0, Some((code, 1))),
                (1, None),
                (1, Some((code, 0))),
                (2, None)
            ]
        );
        let foreign = Principal::Account(chat::FOREIGN | 18);
        let from_elsewhere = super::pieces(
            &blocks[..1],
            &Names::empty(),
            chain,
            &Programs::testing(),
            Some(&foreign),
            &|_| false,
            true,
            NONE,
            false,
        );
        assert_eq!(
            from_elsewhere.len(),
            1,
            "another network's sentence embeds nothing"
        );
        let older = super::pieces(
            &blocks,
            &Names::empty(),
            chain,
            &Programs::testing(),
            None,
            &|_| false,
            false,
            NONE,
            false,
        );
        assert!(
            older
                .iter()
                .all(|(_, piece)| matches!(piece, Piece::Conversation(_))),
            "a host before embeds draws the links as their text"
        );
    }

    #[test]
    fn pipes_without_a_separator_under_them_stay_paragraphs() {
        let blocks = vec![plain("| a | b |"), plain("| 1 | 2 |"), plain("|---|")];
        let pieces = pieces(&blocks, &Names::empty(), "", None, &|_| false, true, NONE);
        assert_eq!(pieces.len(), 3);
        assert!(
            pieces
                .iter()
                .all(|(_, piece)| matches!(piece, Piece::Conversation(_)))
        );
    }

    #[test]
    fn an_escaped_pipe_stays_in_its_cell_and_a_short_row_is_padded() {
        let blocks = vec![plain("| a \\| b | c |"), plain("|:--|--:|"), plain("| 1")];
        let pieces = pieces(&blocks, &Names::empty(), "", None, &|_| false, true, NONE);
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
        let pieces = pieces(&blocks, &Names::empty(), "", None, &|_| false, true, NONE);
        let (_, Piece::Markdown(markdown::Block::Heading(2, text))) = &pieces[0] else {
            panic!("a level-2 heading");
        };
        assert_eq!(text.text, "Results");
        assert!(
            pieces[1..]
                .iter()
                .all(|(_, piece)| matches!(piece, Piece::Conversation(_)))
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
        let pieces = pieces(&blocks, &Names::empty(), "", None, &|_| false, true, NONE);
        let [(_, Piece::Markdown(markdown::Block::Table(rows)))] = &pieces[..] else {
            panic!("one table");
        };
        let cell = &rows[0][0];
        assert_eq!(cell.text, Names::empty().mention(&Principal::Account(8)));
        assert_eq!(cell.runs[0].1.link.as_deref(), Some("8"));
    }

    fn attached(name: &str, content_type: &str) -> Block {
        Block::Attachment(Attachment {
            path: format!("/chat/general/m4/{name}"),
            snapshot: [0; 32],
            name: name.into(),
            size: 1,
            content_type: content_type.into(),
        })
    }

    #[test]
    fn an_svg_joins_the_gallery_where_the_host_draws_one() {
        let blocks = vec![
            attached("a.png", "image/png"),
            attached("H.svg", "image/svg+xml"),
        ];
        let shows = Shows { svg: true };
        let pieces = pieces(&blocks, &Names::empty(), "", None, &|_| false, true, shows);
        let [(0, Piece::Gallery(pictures))] = &pieces[..] else {
            panic!("one gallery of both");
        };
        let names: Vec<&str> = pictures.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names, ["a.png", "H.svg"]);
    }

    #[test]
    fn a_video_joins_the_gallery_only_where_the_host_plays_one() {
        let blocks = vec![
            attached("a.png", "image/png"),
            attached("clip.mp4", "video/mp4"),
        ];
        let stored = Programs::testing();
        let names = Names::empty();
        let drawn = |plays| {
            super::pieces(
                &blocks,
                &names,
                "",
                &stored,
                None,
                &|_| false,
                true,
                NONE,
                plays,
            )
        };
        let played = drawn(true);
        let [(0, Piece::Gallery(files))] = &played[..] else {
            panic!("one gallery of the picture and the video");
        };
        let named: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(named, ["a.png", "clip.mp4"]);
        let unplayed = drawn(false);
        let [
            (0, Piece::Conversation(Block::Attachment(picture))),
            (1, Piece::Conversation(Block::Attachment(video))),
        ] = &unplayed[..]
        else {
            panic!("the picture alone, then the video as a file");
        };
        assert_eq!(
            (picture.name.as_str(), video.name.as_str()),
            ("a.png", "clip.mp4")
        );
    }

    #[test]
    fn only_files_the_app_draws_as_pictures_join_a_gallery() {
        let blocks = vec![
            attached("a.png", "image/png"),
            attached("H.svg", "image/svg+xml"),
            attached("c.jpg", "image/jpeg"),
        ];
        let pieces = pieces(&blocks, &Names::empty(), "", None, &|_| false, true, NONE);
        let [
            (0, Piece::Gallery(pictures)),
            (1, Piece::Conversation(Block::Attachment(svg))),
        ] = &pieces[..]
        else {
            panic!("a gallery of the two pictures, then the SVG as a file");
        };
        let names: Vec<&str> = pictures.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names, ["a.png", "c.jpg"]);
        assert_eq!(svg.name, "H.svg");
    }
}
