//! A message's blocks read into a document (`prose`), as a view draws them and a letter is written:
//! mentions by roster name, list and quote lines grouped, and GFM tables and headings read as one
//! block; and a document as the markdown a person types it in (`typed`). Whoever needs it turns it on
//! (feature `document`).
use design::names::Names;
use messaging_trait::message::{fence_for, typed_spans};
use messaging_trait::{Block, ListMarker, Mark, Principal, Span, list_depths, list_item};
use prose::{Marks, Text};

const BULLET: &str = "•";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mentions {
    PressThroughToAccount,
    NameOnly,
}

pub fn read(blocks: &[Block], names: &Names, mentions: Mentions) -> Vec<prose::Block> {
    let mut document: Vec<prose::Block> = Vec::new();
    let depths = list_depths(blocks);
    let mut at = 0;
    while at < blocks.len() {
        if let Some((rows, taken)) = table(&blocks[at..], names, mentions) {
            document.push(prose::Block::Table(rows));
            at += taken;
            continue;
        }
        let block = &blocks[at];
        let depth = depths[at];
        at += 1;
        if let Some((level, title)) = heading(block, names, mentions) {
            document.push(prose::Block::Heading(level, title));
            continue;
        }
        let drawn = match block {
            Block::Paragraph(spans) => match list_item(spans) {
                Some((marker, item)) => {
                    let paragraph = prose::Block::Paragraph(text(&item, names, mentions));
                    let item = prose::Block::Item(list_marker(marker), vec![paragraph]);
                    nest(&mut document, depth, item);
                    continue;
                }
                None => prose::Block::Paragraph(text(spans, names, mentions)),
            },
            Block::Quote(spans) => {
                let line = prose::Block::Paragraph(text(spans, names, mentions));
                if let Some(prose::Block::Quote(lines)) = document.last_mut() {
                    lines.push(line);
                    continue;
                }
                prose::Block::Quote(vec![line])
            }
            Block::Code { lang, text: code } => {
                prose::Block::Code(lang.clone().unwrap_or_default(), code.clone())
            }
            Block::Divider => prose::Block::Rule,
            Block::Attachment(file) => plain(&file.name),
            Block::Notice(notice) => plain(&messaging_trait::notice_text(notice)),
            Block::Citations(citations) => plain(&messaging_trait::citations::text(citations)),
            Block::Details {
                summary,
                blocks: folded,
            } => {
                if !summary.is_empty() {
                    document.push(prose::Block::Paragraph(text(summary, names, mentions)));
                }
                document.extend(read(folded, names, mentions));
                continue;
            }
        };
        document.push(drawn);
    }
    document
}

/// A document as a person types it, an empty line between two of its blocks that are not of one list.
pub fn typed(document: &[prose::Block]) -> String {
    let is_item = |block: &prose::Block| matches!(block, prose::Block::Item(..));
    let lists = document.chunk_by(|one, next| is_item(one) & is_item(next));
    let lists = lists.map(|list| list.iter().map(typed_block).collect::<Vec<_>>().join("\n"));
    lists.collect::<Vec<_>>().join("\n\n")
}

fn typed_block(block: &prose::Block) -> String {
    match block {
        prose::Block::Heading(level, text) => {
            format!("{} {}", "#".repeat(*level), typed_line(text))
        }
        prose::Block::Paragraph(text) => typed_line(text),
        prose::Block::Item(marker, body) => {
            let body: Vec<String> = body.iter().map(typed_block).collect();
            led(&body.join("\n"), &typed_marker(marker), "  ")
        }
        prose::Block::Code(lang, code) => {
            let fence = fence_for(code);
            format!("{fence}{lang}\n{code}\n{fence}")
        }
        prose::Block::Quote(body) => led(&typed(body), "> ", "> "),
        prose::Block::Rule => "---".to_owned(),
        prose::Block::Table(rows) => {
            let row = |cells: Vec<String>| format!("| {} |", cells.join(" | "));
            let cell = |text: &Text| typed_line(text).replace('\n', " ").replace('|', "\\|");
            let mut rows = rows.iter();
            let head: Vec<String> = rows.next().into_iter().flatten().map(cell).collect();
            let rule = vec!["---".to_owned(); head.len()];
            let under = rows.map(|cells| cells.iter().map(cell).collect());
            let lines = [head, rule].into_iter().chain(under).map(row);
            lines.collect::<Vec<_>>().join("\n")
        }
    }
}

fn typed_marker(marker: &prose::Marker) -> String {
    match marker {
        prose::Marker::Sign(sign) if sign == BULLET => "- ".to_owned(),
        prose::Marker::Sign(sign) => format!("{sign} "),
        prose::Marker::Task { done: true } => "- [x] ".to_owned(),
        prose::Marker::Task { done: false } => "- [ ] ".to_owned(),
    }
}

fn led(words: &str, first: &str, under: &str) -> String {
    let lines = words.split('\n').enumerate().map(|(at, line)| {
        let leads = if at == 0 { first } else { under };
        format!("{leads}{line}").trim_end().to_owned()
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn typed_line(text: &Text) -> String {
    let spans = text.pieces().into_iter().map(|(words, marks)| {
        let link = marks.link.filter(|link| link != words);
        let marks = [
            marks.bold.then_some(Mark::Bold),
            marks.italic.then_some(Mark::Italic),
            marks.code.then_some(Mark::Code),
            link.map(Mark::Link),
        ];
        Span {
            text: words.to_owned(),
            marks: marks.into_iter().flatten().collect(),
        }
    });
    typed_spans(&spans.collect::<Vec<_>>())
}

/// A document another program keeps as markdown, with each mention in it drawn by name.
pub fn mentions_named(document: &[prose::Block], names: &Names) -> Vec<prose::Block> {
    prose::labels::redrawn(document, &|shown, marks| {
        let holds_one = !marks.code && shown.contains("<@");
        holds_one.then(|| named(shown, names))
    })
}

fn named(words: &str, names: &Names) -> String {
    let chars: Vec<char> = words.chars().collect();
    let mut named = String::with_capacity(words.len());
    let mut at = 0;
    while at < chars.len() {
        match messaging_trait::message::mention_at(&chars, at) {
            Some((principal, taken)) => {
                named.push_str(&names.mention(&principal));
                at += taken;
            }
            None => {
                named.push(chars[at]);
                at += 1;
            }
        }
    }
    named
}

pub fn one_line(blocks: &[Block], names: &Names) -> String {
    on_one_line(&read(blocks, names, Mentions::NameOnly))
}

pub struct Lead {
    pub words: String,
    pub goes_on: bool,
}

pub fn lead(blocks: &[Block], names: &Names) -> Lead {
    let document = read(blocks, names, Mentions::NameOnly);
    let is_prose = |block: &prose::Block| {
        matches!(
            block,
            prose::Block::Heading(..) | prose::Block::Paragraph(_)
        )
    };
    let first_other = document.iter().position(|block| !is_prose(block));
    let (prose, rest) = document.split_at(first_other.unwrap_or(document.len()));
    let words = on_one_line(prose);
    match words.is_empty() {
        true => Lead {
            words: on_one_line(&document),
            goes_on: false,
        },
        false => Lead {
            words,
            goes_on: !rest.is_empty(),
        },
    }
}

/// The words of a document already read, on one line.
pub fn on_one_line(document: &[prose::Block]) -> String {
    let mut words = Vec::new();
    for block in document {
        words_of(block, &mut words);
    }
    words
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn words_of(block: &prose::Block, words: &mut Vec<String>) {
    match block {
        prose::Block::Heading(_, text) | prose::Block::Paragraph(text) => {
            words.push(text.text.clone());
        }
        prose::Block::Item(marker, body) => {
            if let prose::Marker::Sign(sign) = marker {
                words.push(sign.clone());
            }
            for block in body {
                words_of(block, words);
            }
        }
        prose::Block::Quote(body) => {
            for block in body {
                words_of(block, words);
            }
        }
        prose::Block::Code(_, code) => words.push(code.clone()),
        prose::Block::Rule => {}
        prose::Block::Table(rows) => {
            words.extend(rows.iter().flatten().map(|cell| cell.text.clone()));
        }
    }
}

/// The table the first of `blocks` opens, its header row first, and how many of them it takes. A message keeps no
/// blank line between two tables, so a row over a rule of its own opens the next one. A row of single dashes is no
/// rule there: people write one for cells that hold nothing.
pub fn table(
    blocks: &[Block],
    names: &Names,
    mentions: Mentions,
) -> Option<(Vec<Vec<Text>>, usize)> {
    let row_at = |at: usize| match blocks.get(at) {
        Some(Block::Paragraph(spans)) => row(spans, names, mentions),
        _ => None,
    };
    let head = row_at(0)?;
    if !is_ruled(&head, &row_at(1)?) {
        return None;
    }
    let width = head.len();
    let mut rows = vec![head];
    let mut next = row_at(2);
    while let Some(mut cells) = next {
        next = row_at(rows.len() + 2);
        let opens_a_table = next.as_ref().is_some_and(|under| {
            let holds_nothing = under.iter().all(|cell| cell.text == "-");
            !holds_nothing && is_ruled(&cells, under)
        });
        if opens_a_table {
            break;
        }
        cells.resize(width, Text::default());
        rows.push(cells);
    }
    let taken = rows.len() + 1;
    Some((rows, taken))
}

fn is_ruled(head: &[Text], under: &[Text]) -> bool {
    under.len() == head.len() && under.iter().all(|cell| is_rule(&cell.text))
}

fn row(spans: &[Span], names: &Names, mentions: Mentions) -> Option<Vec<Text>> {
    if !spans.first()?.text.trim_start().starts_with('|') {
        return None;
    }
    let mut cells = vec![Text::default()];
    for span in spans {
        let (words, marks) = run(span, names, mentions);
        let mut rest = words.as_str();
        while let Some(at) = cell_end(rest) {
            push(&mut cells, &rest[..at], &marks);
            cells.push(Text::default());
            rest = &rest[at + 1..];
        }
        push(&mut cells, rest, &marks);
    }
    cells.remove(0);
    if cells.last().is_some_and(|cell| cell.text.trim().is_empty()) {
        cells.pop();
    }
    let cells: Vec<Text> = cells.iter().map(Text::trimmed).collect();
    (!cells.is_empty()).then_some(cells)
}

fn push(cells: &mut [Text], words: &str, marks: &Marks) {
    if let Some(cell) = cells.last_mut() {
        cell.push(&words.replace("\\|", "|"), marks.clone());
    }
}

// A `|` right behind a backslash is one of the cell's own, however many backslashes stand there.
fn cell_end(text: &str) -> Option<usize> {
    let ends = |at: &usize| !text[..*at].ends_with('\\');
    text.match_indices('|').map(|(at, _)| at).find(ends)
}

fn is_rule(cell: &str) -> bool {
    let cell = cell.strip_prefix(':').unwrap_or(cell);
    let cell = cell.strip_suffix(':').unwrap_or(cell);
    !cell.is_empty() && cell.bytes().all(|byte| byte == b'-')
}

pub fn heading(block: &Block, names: &Names, mentions: Mentions) -> Option<(usize, Text)> {
    let Block::Paragraph(spans) = block else {
        return None;
    };
    let first = spans.first().filter(|span| span.marks.is_empty())?;
    let level = first.text.bytes().take_while(|byte| *byte == b'#').count();
    let rest = first.text[level..].strip_prefix(' ')?;
    if !(1..=6).contains(&level) {
        return None;
    }
    let mut title = Text::default();
    title.push(rest, Marks::default());
    for span in &spans[1..] {
        let (words, marks) = run(span, names, mentions);
        title.push(&words, marks);
    }
    let title = title.trimmed();
    (!title.text.is_empty()).then_some((level, title))
}

fn text(spans: &[Span], names: &Names, mentions: Mentions) -> Text {
    let mut text = Text::default();
    for span in spans {
        let (words, marks) = run(span, names, mentions);
        text.push(&words, marks);
    }
    text
}

fn run(span: &Span, names: &Names, mentions: Mentions) -> (String, Marks) {
    let mut words = span.text.clone();
    let mut marks = Marks::default();
    let mut mention = None;
    for mark in &span.marks {
        match mark {
            Mark::Bold => marks.bold = true,
            Mark::Italic => marks.italic = true,
            Mark::Code => marks.code = true,
            Mark::Citation(_) | Mark::RoomMention(_) => {}
            Mark::Link(url) => marks.link = Some(url.clone()),
            Mark::Mention(principal) => {
                words = names.mention(principal);
                mention = match (mentions, principal) {
                    (Mentions::PressThroughToAccount, Principal::Account(account)) => {
                        Some(account.to_string())
                    }
                    _ => None,
                };
            }
        }
    }
    marks.link = marks.link.or(mention);
    (words, marks)
}

fn nest(blocks: &mut Vec<prose::Block>, depth: usize, item: prose::Block) {
    let parent = match blocks.last_mut() {
        Some(prose::Block::Item(_, body)) if depth > 0 => Some(body),
        _ => None,
    };
    match parent {
        Some(body) => nest(body, depth - 1, item),
        None => blocks.push(item),
    }
}

fn list_marker(marker: ListMarker) -> prose::Marker {
    prose::Marker::Sign(match marker {
        ListMarker::Bullet => BULLET.into(),
        ListMarker::Ordered(number) => format!("{number}."),
    })
}

fn plain(words: &str) -> prose::Block {
    let mut text = Text::default();
    text.push(words, Marks::default());
    prose::Block::Paragraph(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use identity_contract::{Kind, Profile};

    fn roster() -> Names {
        Names::from_roster([Profile {
            number: 56,
            name: "crosshash".into(),
            kind: Kind::User,
        }])
    }

    fn paragraph(block: &prose::Block) -> &Text {
        match block {
            prose::Block::Paragraph(text) => text,
            other => panic!("not a paragraph: {other:?}"),
        }
    }

    #[test]
    fn one_line_names_each_mention_and_a_file_by_its_name() {
        let mut blocks = messaging_trait::parse_message("<@56> In Korean please\n- one\n# Plan");
        blocks.push(Block::Details {
            summary: Vec::new(),
            blocks: vec![Block::Attachment(messaging_trait::message::Attachment {
                path: "/shared/notes.txt".into(),
                snapshot: [0; 32],
                name: "notes.txt".into(),
                size: 3,
                content_type: "text/plain".into(),
            })],
        });
        assert_eq!(
            one_line(&blocks, &roster()),
            "@crosshash In Korean please • one Plan notes.txt"
        );
        let unheard = messaging_trait::parse_message("<@7> hi");
        assert_eq!(one_line(&unheard, &Names::empty()), "@account-7 hi");
    }

    #[test]
    fn a_message_leads_with_its_paragraphs_up_to_a_list_code_or_a_table() {
        let leads = |source: &str| {
            let lead = lead(&messaging_trait::parse_message(source), &roster());
            (lead.words, lead.goes_on)
        };
        let whole = |words: &str| (words.to_owned(), false);
        let more = |words: &str| (words.to_owned(), true);
        assert_eq!(leads("Which day?"), whole("Which day?"));
        assert_eq!(leads("One.\n\nTwo."), whole("One. Two."));
        assert_eq!(
            leads("Two are left.\n- shots\n- notes"),
            more("Two are left.")
        );
        assert_eq!(leads("Run it:\n```\nls\n```\nThen look."), more("Run it:"));
        assert_eq!(leads("- shots\n- notes"), whole("• shots • notes"));
        assert_eq!(leads("```\nls\n```"), whole("ls"));
    }

    #[test]
    fn a_row_over_a_rule_of_its_own_opens_the_next_table_and_one_of_dashes_is_a_row() {
        let tables = |source: &str| -> Vec<Vec<Vec<String>>> {
            let blocks = messaging_trait::parse_message(source);
            (read(&blocks, &roster(), Mentions::NameOnly).iter())
                .map(|block| {
                    let prose::Block::Table(rows) = block else {
                        panic!("not a table: {block:?}")
                    };
                    let words =
                        |row: &Vec<Text>| row.iter().map(|cell| cell.text.clone()).collect();
                    rows.iter().map(words).collect()
                })
                .collect()
        };
        let touching =
            "| a | b |\n|---|---|\n| 1 | 2 |\n\n| c | d | e |\n|---|:--:|---|\n| 3 | 4 | 5 |";
        assert_eq!(
            tables(touching),
            [
                vec![vec!["a", "b"], vec!["1", "2"]],
                vec![vec!["c", "d", "e"], vec!["3", "4", "5"]]
            ]
        );
        assert_eq!(
            tables("| a | b |\n|---|---|\n| 1 | 2 |\n| - | - |\n| 3 |"),
            [[["a", "b"], ["1", "2"], ["-", "-"], ["3", ""]]]
        );
    }

    #[test]
    fn a_mention_reads_as_its_name_and_the_marks_chat_parsed_stay() {
        let blocks =
            messaging_trait::parse_message("**Looks** good, `ok` <@56> and <@7>\n- one\n> a\n> b");
        let document = read(&blocks, &roster(), Mentions::NameOnly);
        let line = paragraph(&document[0]);
        assert_eq!(line.text, "Looks good, ok @crosshash and @account-7");
        let bold = Marks {
            bold: true,
            ..Marks::default()
        };
        let code = Marks {
            code: true,
            ..Marks::default()
        };
        assert_eq!(line.runs, vec![(0..5, bold), (12..14, code)]);
        let prose::Block::Item(marker, item) = &document[1] else {
            panic!("not an item: {:?}", document[1]);
        };
        assert_eq!(marker, &prose::Marker::Sign("•".into()));
        assert_eq!(paragraph(&item[0]).text, "one");
        let prose::Block::Quote(lines) = &document[2] else {
            panic!("not a quote: {:?}", document[2]);
        };
        let quoted: Vec<_> = lines
            .iter()
            .map(|line| paragraph(line).text.as_str())
            .collect();
        assert_eq!(quoted, ["a", "b"]);
        assert_eq!(document.len(), 3);
    }

    #[test]
    fn a_mention_in_a_document_kept_as_markdown_reads_as_its_name_outside_code() {
        let mut line = Text::default();
        line.push("cc <@56>, not <@me> or ", Marks::default());
        let code = Marks {
            code: true,
            ..Marks::default()
        };
        line.push("<@56>", code.clone());
        line.push(" <@7", Marks::default());
        let fence = prose::Block::Code("text".into(), "<@56>".into());
        let written = [
            prose::Block::Quote(vec![prose::Block::Paragraph(line)]),
            fence.clone(),
        ];
        let document = mentions_named(&written, &roster());
        let prose::Block::Quote(quoted) = &document[0] else {
            panic!("not a quote: {:?}", document[0]);
        };
        let line = paragraph(&quoted[0]);
        assert_eq!(line.text, "cc @crosshash, not <@me> or <@56> <@7");
        assert_eq!(line.runs, vec![(28..33, code)]);
        assert_eq!(document[1], fence);
    }

    #[test]
    fn an_indented_item_nests_under_the_item_above_it_and_a_plain_line_stays_trimmed() {
        let blocks = messaging_trait::parse_message(
            "1. fixed\n   - same name, same id\n     - shape shows\n2. random\n  plain stays trimmed",
        );
        assert_eq!(list_depths(&blocks), [0, 1, 2, 0, 0]);
        assert_eq!(
            messaging_trait::plain_text(&blocks[4..]),
            "plain stays trimmed"
        );
        let document = read(&blocks, &roster(), Mentions::NameOnly);
        let [
            prose::Block::Item(first, fixed),
            prose::Block::Item(second, _),
            prose::Block::Paragraph(plain),
        ] = document.as_slice()
        else {
            panic!("two items and a line: {document:?}");
        };
        assert_eq!(first, &prose::Marker::Sign("1.".into()));
        assert_eq!(second, &prose::Marker::Sign("2.".into()));
        assert_eq!(plain.text, "plain stays trimmed");
        let [prose::Block::Paragraph(_), prose::Block::Item(_, same)] = fixed.as_slice() else {
            panic!("fixed holds its item: {fixed:?}");
        };
        let [prose::Block::Paragraph(said), prose::Block::Item(_, shape)] = same.as_slice() else {
            panic!("the item holds its own: {same:?}");
        };
        assert_eq!(said.text, "same name, same id");
        assert_eq!(paragraph(&shape[0]).text, "shape shows");
    }

    #[test]
    fn an_item_back_out_to_a_shallower_indent_sits_beside_the_item_it_dedents_to() {
        let blocks = messaging_trait::parse_message("- a\n    - b\n  - c\n- d");
        assert_eq!(list_depths(&blocks), [0, 1, 1, 0]);
    }

    #[test]
    fn a_document_is_typed_as_the_markdown_that_reads_as_it() {
        let written = "## Results\n\n**All** of `it` _is_ [here](https://example.com/7), so https://example.org/ too\n\n\
            1. fixed\n  - same *name*\n    - shape\n2. random\n\n> Which?\n\n---\n\n\
            ```rust\nfn a() {}\n\n```\n\n| a \\| b | c |\n| --- | --- |\n| **1** | 2 |";
        let read = |typed: &str| {
            let blocks = messaging_trait::parse_message(typed);
            read(&blocks, &Names::empty(), Mentions::NameOnly)
        };
        let document = read(written);
        assert_eq!(document.len(), 8, "{document:?}");
        let again = typed(&document);
        assert_eq!(read(&again), document, "{again}");
        assert!(again.contains("so https://example.org/ too"), "{again}");
    }

    #[test]
    fn a_table_and_a_heading_read_as_one_and_a_mention_presses_through_only_when_asked() {
        let blocks = messaging_trait::parse_message(
            "## Results\n| who | verdict |\n| --- | --- |\n| <@56> | clean |",
        );
        let pressed = read(&blocks, &roster(), Mentions::PressThroughToAccount);
        let [prose::Block::Heading(2, title), prose::Block::Table(rows)] = pressed.as_slice()
        else {
            panic!("a heading and a table: {pressed:?}");
        };
        assert_eq!(title.text, "Results");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1][0].text, "@crosshash");
        assert_eq!(rows[1][0].runs[0].1.link.as_deref(), Some("56"));
        let named = read(&blocks, &roster(), Mentions::NameOnly);
        let [_, prose::Block::Table(rows)] = named.as_slice() else {
            panic!("a heading and a table: {named:?}");
        };
        assert_eq!(rows[1][0].text, "@crosshash");
        assert!(rows[1][0].runs.is_empty());
    }
}
