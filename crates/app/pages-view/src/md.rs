//! A page's markdown as blocks. Each block keeps the bytes it was read from and the blank lines
//! before it, so writing a page gives back every byte of a block nobody changed.
use crate::inline::{self, Inline, Names};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The page's title, a first-level heading that opens the file.
    Title,
    /// A paragraph.
    Paragraph,
    /// A heading of level one to six.
    Heading(u8),
    /// A bulleted list item.
    Bullet { indent: u8 },
    /// A numbered list item.
    Numbered { indent: u8, number: u32 },
    /// A to-do list item.
    Todo { indent: u8, done: bool },
    /// A quote.
    Quote,
    /// A GitHub alert, `> [!NOTE]`.
    Callout(String),
    /// A `<details>` block: its summary and the blocks inside.
    Toggle { open: bool },
    /// A fenced code block.
    Code { lang: String },
    /// A thematic break.
    Divider,
    /// A GitHub table: its rows, the first the header, and each column's alignment.
    Table { aligns: Vec<String> },
    /// An image on its own line.
    Image { url: String },
    /// Markdown this editor keeps as it is: HTML, front matter, definitions.
    Raw,
    /// A duck:// link alone on its line in angle brackets, shown as `show` says; markdown keeps
    /// the link alone, so a read shows it as a card.
    Embed { link: String, show: pages::Show },
}

impl Kind {
    pub(crate) fn is_list(&self) -> bool {
        matches!(
            self,
            Kind::Bullet { .. } | Kind::Numbered { .. } | Kind::Todo { .. }
        )
    }

    pub(crate) fn indent(&self) -> u8 {
        match self {
            Kind::Bullet { indent } | Kind::Numbered { indent, .. } | Kind::Todo { indent, .. } => {
                *indent
            }
            _ => 0,
        }
    }

    pub(crate) fn has_inline(&self) -> bool {
        !matches!(
            self,
            Kind::Code { .. } | Kind::Raw | Kind::Divider | Kind::Table { .. } | Kind::Embed { .. }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Block {
    pub(crate) kind: Kind,
    pub(crate) inline: Inline,
    pub(crate) children: Vec<Block>,
    pub(crate) rows: Vec<Vec<Inline>>,
    pub(crate) gap: Option<String>,
    pub(crate) read: Option<Box<Read>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Read {
    kind: Kind,
    inline: Inline,
    children: Vec<Block>,
    rows: Vec<Vec<Inline>>,
    pub(crate) source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Page {
    pub(crate) lead: String,
    pub(crate) blocks: Vec<Block>,
    pub(crate) tail: String,
}

impl Block {
    pub(crate) fn new(kind: Kind, inline: Inline) -> Self {
        Self {
            kind,
            inline,
            children: Vec::new(),
            rows: Vec::new(),
            gap: None,
            read: None,
        }
    }

    pub(crate) fn untouched(&self) -> Option<&str> {
        let read = self.read.as_ref()?;
        let same = (read.kind == self.kind)
            & (read.inline == self.inline)
            & (read.children == self.children)
            & (read.rows == self.rows);
        same.then_some(read.source.as_str())
    }

    pub(crate) fn markdown(&self) -> String {
        match self.untouched() {
            Some(source) => source.to_owned(),
            None => canonical(self),
        }
    }

    pub(crate) fn is_empty_paragraph(&self) -> bool {
        (self.kind == Kind::Paragraph) & self.inline.text.trim().is_empty()
    }
}

pub(crate) fn parse(source: &str, names: &Names) -> Page {
    let lines = lines(source);
    let (mut blocks, end) = read_blocks(source, &lines, 0, names, true);
    let lead = match blocks.first_mut() {
        Some(first) => first.gap.take().unwrap_or_default(),
        None => String::new(),
    };
    Page {
        lead,
        blocks,
        tail: source[end..].to_owned(),
    }
}

pub(crate) fn write(page: &Page) -> String {
    let mut out = String::new();
    write_blocks(&page.blocks, &mut out);
    match out.is_empty() {
        true => page.tail.clone(),
        false => format!("{}{out}{}", page.lead, page.tail),
    }
}

fn write_blocks(blocks: &[Block], out: &mut String) {
    let mut previous: Option<&Block> = None;
    for block in blocks {
        let dropped = block.is_empty_paragraph() & block.untouched().is_none();
        if dropped {
            continue;
        }
        let gap = gap_before(previous, block);
        out.push_str(&gap);
        out.push_str(&block.markdown());
        previous = Some(block);
    }
}

fn gap_before(previous: Option<&Block>, block: &Block) -> String {
    let Some(previous) = previous else {
        return String::new();
    };
    let both_lists = previous.kind.is_list() & block.kind.is_list();
    let absorbs = matches!(
        previous.kind,
        Kind::Paragraph | Kind::Quote | Kind::Callout(_) | Kind::Table { .. } | Kind::Raw
    ) | previous.kind.is_list();
    let continues = matches!(
        block.kind,
        Kind::Paragraph | Kind::Raw | Kind::Quote | Kind::Callout(_)
    );
    let needs_a_blank_line = absorbs & continues & !both_lists;
    let kept = block.gap.clone().filter(|gap| {
        let blank = gap.matches('\n').count() >= 2;
        let fits = blank | !needs_a_blank_line;
        fits & gap.contains('\n')
    });
    match (kept, both_lists) {
        (Some(gap), _) => gap,
        (None, true) => "\n".to_owned(),
        (None, false) => "\n\n".to_owned(),
    }
}

fn lines(source: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    for (at, byte) in source.bytes().enumerate() {
        if byte == b'\n' {
            out.push((start, at));
            start = at + 1;
        }
    }
    if start < source.len() {
        out.push((start, source.len()));
    }
    out
}

fn text(source: &str, line: (usize, usize)) -> &str {
    source[line.0..line.1].trim_end_matches('\r')
}

fn leading_spaces(line: &str) -> usize {
    line.bytes().take_while(|byte| *byte == b' ').count()
}

fn read_blocks(
    source: &str,
    lines: &[(usize, usize)],
    region_start: usize,
    names: &Names,
    page_start: bool,
) -> (Vec<Block>, usize) {
    let mut blocks: Vec<Block> = Vec::new();
    let mut previous_end = region_start;
    let mut at = 0;
    while at < lines.len() {
        if text(source, lines[at]).trim().is_empty() {
            at += 1;
            continue;
        }
        let first = page_start & blocks.is_empty();
        let (mut block, next) = read_block(source, lines, at, names, first);
        let start = lines[at].0;
        let end = lines[next - 1].1;
        block.gap = Some(source[previous_end..start].to_owned());
        block.read = Some(Box::new(Read {
            kind: block.kind.clone(),
            inline: block.inline.clone(),
            children: block.children.clone(),
            rows: block.rows.clone(),
            source: source[start..end].to_owned(),
        }));
        blocks.push(block);
        previous_end = end;
        at = next;
    }
    (blocks, previous_end)
}

fn read_block(
    source: &str,
    lines: &[(usize, usize)],
    at: usize,
    names: &Names,
    first: bool,
) -> (Block, usize) {
    let line = text(source, lines[at]);
    let trimmed = line.trim_start();
    let indented_code = leading_spaces(line) >= 4;
    let front_matter = (first & (line == "---"))
        .then(|| (at + 1..lines.len()).find(|index| text(source, lines[*index]) == "---"))
        .flatten();
    if let Some(end) = front_matter {
        return (raw(source, lines, at, end + 1), end + 1);
    }
    if indented_code {
        return paragraph(source, lines, at, names);
    }
    if let Some(fence) = fence(trimmed) {
        return code(source, lines, at, fence, leading_spaces(line));
    }
    if let Some((level, words)) = heading(trimmed) {
        let kind = match (first, level) {
            (true, 1) => Kind::Title,
            _ => Kind::Heading(level),
        };
        return (Block::new(kind, inline::parse(words, names)), at + 1);
    }
    if is_divider(trimmed) {
        return (Block::new(Kind::Divider, Inline::default()), at + 1);
    }
    if trimmed.starts_with("<details") {
        return toggle(source, lines, at, names);
    }
    if trimmed.starts_with('>') {
        return quote(source, lines, at, names);
    }
    if starts_table(source, lines, at) {
        return table(source, lines, at, names);
    }
    if let Some(item) = list_item(line) {
        return list(source, lines, at, item, names);
    }
    if let Some((alt, url)) = image(trimmed) {
        return (
            Block::new(
                Kind::Image {
                    url: url.to_owned(),
                },
                inline::parse(alt, names),
            ),
            at + 1,
        );
    }
    if let Some(link) = embedded(trimmed) {
        let show = pages::Show::Card;
        return (
            Block::new(Kind::Embed { link, show }, Inline::default()),
            at + 1,
        );
    }
    let mention = trimmed.starts_with("<@");
    let html = trimmed.starts_with('<') & !mention;
    let definition = is_definition(trimmed);
    if html | definition {
        let end = (at..lines.len())
            .find(|index| text(source, lines[*index]).trim().is_empty())
            .unwrap_or(lines.len());
        return (raw(source, lines, at, end), end);
    }
    paragraph(source, lines, at, names)
}

fn raw(source: &str, lines: &[(usize, usize)], from: usize, to: usize) -> Block {
    let joined = (from..to)
        .map(|index| text(source, lines[index]))
        .collect::<Vec<_>>()
        .join("\n");
    Block::new(Kind::Raw, Inline::plain(joined))
}

fn fence(line: &str) -> Option<(char, usize, &str)> {
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let run = line.chars().take_while(|c| *c == mark).count();
    let info = line[run..].trim();
    let backticks_in_info = (mark == '`') & info.contains('`');
    if (run < 3) | backticks_in_info {
        return None;
    }
    Some((mark, run, info))
}

fn code(
    source: &str,
    lines: &[(usize, usize)],
    at: usize,
    (mark, run, info): (char, usize, &str),
    indent: usize,
) -> (Block, usize) {
    let closes = |index: &usize| {
        let line = text(source, lines[*index]).trim_start();
        let count = line.chars().take_while(|c| *c == mark).count();
        (count >= run) & line[count..].trim().is_empty()
    };
    let end = (at + 1..lines.len()).find(closes);
    let body_end = end.unwrap_or(lines.len());
    let body = (at + 1..body_end)
        .map(|index| {
            let line = text(source, lines[index]);
            let strip = leading_spaces(line).min(indent);
            &line[strip..]
        })
        .collect::<Vec<_>>()
        .join("\n");
    let next = end.map_or(lines.len(), |end| end + 1);
    let kind = Kind::Code {
        lang: info.to_owned(),
    };
    (Block::new(kind, Inline::plain(body)), next)
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let level = line.bytes().take_while(|byte| *byte == b'#').count();
    let rest = &line[level..];
    let spaced = rest.is_empty() | rest.starts_with(' ') | rest.starts_with('\t');
    let in_range = (1..=6).contains(&level);
    if !(spaced & in_range) {
        return None;
    }
    Some((level as u8, rest.trim()))
}

fn is_divider(line: &str) -> bool {
    let marks: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    let Some(first) = marks.chars().next() else {
        return false;
    };
    let one_kind = marks.chars().all(|c| c == first);
    matches!(first, '-' | '*' | '_') & one_kind & (marks.len() >= 3)
}

fn toggle(source: &str, lines: &[(usize, usize)], at: usize, names: &Names) -> (Block, usize) {
    let mut depth = 0i32;
    let mut close = None;
    for (index, line) in lines.iter().enumerate().skip(at) {
        let line = text(source, *line);
        depth += line.matches("<details").count() as i32;
        depth -= line.matches("</details>").count() as i32;
        if depth <= 0 {
            close = Some(index);
            break;
        }
    }
    let opening = text(source, lines[at]);
    let summary_line = close.and_then(|close| {
        (at..close).find(|index| text(source, lines[*index]).contains("<summary>"))
    });
    let shape = close.zip(summary_line).filter(|(close, summary)| {
        let closing = text(source, lines[*close]).trim() == "</details>";
        let summary_text = text(source, lines[*summary]);
        let summary_closed = summary_text.contains("</summary>");
        let opening_alone = (*summary == at) | opening.trim_start().starts_with("<details");
        closing & summary_closed & opening_alone & (close > summary)
    });
    let Some((close, summary)) = shape else {
        let end = close.map_or(lines.len(), |close| close + 1);
        return (raw(source, lines, at, end), end);
    };
    let line = text(source, lines[summary]);
    let words_start = line.find("<summary>").expect("a summary") + "<summary>".len();
    let words_end = line.find("</summary>").expect("a closed summary");
    let words = line.get(words_start..words_end).unwrap_or_default();
    let (children, _) = read_blocks(
        source,
        &lines[summary + 1..close],
        lines[summary].1,
        names,
        false,
    );
    let open = opening.contains(" open");
    let mut block = Block::new(Kind::Toggle { open }, inline::parse(words.trim(), names));
    block.children = children;
    (block, close + 1)
}

fn quote(source: &str, lines: &[(usize, usize)], at: usize, names: &Names) -> (Block, usize) {
    let end = (at..lines.len())
        .find(|index| !text(source, lines[*index]).trim_start().starts_with('>'))
        .unwrap_or(lines.len());
    let stripped: Vec<&str> = (at..end)
        .map(|index| {
            let line = text(source, lines[index]).trim_start();
            let line = &line[1..];
            line.strip_prefix(' ').unwrap_or(line)
        })
        .collect();
    let alert = stripped[0]
        .trim()
        .strip_prefix("[!")
        .and_then(|rest| rest.strip_suffix(']'))
        .filter(|word| !word.is_empty() & word.chars().all(|c| c.is_ascii_alphabetic()));
    let (kind, body) = match alert {
        Some(word) => (Kind::Callout(word.to_ascii_uppercase()), &stripped[1..]),
        None => (Kind::Quote, &stripped[..]),
    };
    (
        Block::new(kind, inline::parse(&body.join("\n"), names)),
        end,
    )
}

fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = line.strip_suffix('|').unwrap_or(line);
    let mut out = Vec::new();
    let mut current = String::new();
    let mut escaped = false;
    for each in line.chars() {
        match (each, escaped) {
            ('|', false) => out.push(std::mem::take(&mut current).trim().to_owned()),
            ('\\', false) => {
                escaped = true;
                current.push(each);
                continue;
            }
            _ => current.push(each),
        }
        escaped = false;
    }
    out.push(current.trim().to_owned());
    out
}

fn is_separator(line: &str) -> bool {
    let trimmed = line.trim();
    let cells = cells(trimmed);
    let each_a_rule = cells.iter().all(|cell| {
        let rule = cell.trim_matches(':');
        !rule.is_empty() & rule.chars().all(|c| c == '-')
    });
    trimmed.contains('-') & each_a_rule
}

fn starts_table(source: &str, lines: &[(usize, usize)], at: usize) -> bool {
    let line = text(source, lines[at]).trim_start();
    let next = lines.get(at + 1).map(|next| text(source, *next));
    line.starts_with('|') & next.is_some_and(is_separator)
}

fn table(source: &str, lines: &[(usize, usize)], at: usize, names: &Names) -> (Block, usize) {
    let end = (at + 2..lines.len())
        .find(|index| !text(source, lines[*index]).trim_start().starts_with('|'))
        .unwrap_or(lines.len());
    let aligns = cells(text(source, lines[at + 1]));
    let rows = std::iter::once(at)
        .chain(at + 2..end)
        .map(|index| {
            cells(text(source, lines[index]))
                .iter()
                .map(|cell| inline::parse(&cell.replace("\\|", "|"), names))
                .collect()
        })
        .collect();
    let mut block = Block::new(Kind::Table { aligns }, Inline::default());
    block.rows = rows;
    (block, end)
}

#[derive(Clone, Copy)]
struct Item {
    indent: usize,
    hang: usize,
    content: usize,
    number: Option<u32>,
    todo: Option<bool>,
}

fn list_item(line: &str) -> Option<Item> {
    let indent = leading_spaces(line);
    let rest = &line[indent..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (marker, number) = match rest.as_bytes().first()? {
        b'-' | b'*' | b'+' => (1, None),
        _ if (1..=9).contains(&digits) => {
            let punct = rest[digits..]
                .chars()
                .next()
                .filter(|c| matches!(c, '.' | ')'))?;
            (digits + punct.len_utf8(), rest[..digits].parse().ok())
        }
        _ => return None,
    };
    let after = &rest[marker..];
    let spaced = after.starts_with(' ') | after.is_empty();
    if !spaced {
        return None;
    }
    let body = after.strip_prefix(' ').unwrap_or(after);
    let checkbox = match (number, body.get(..4)) {
        (None, Some("[ ] ")) => Some(false),
        (None, Some("[x] " | "[X] ")) => Some(true),
        _ => None,
    };
    let box_only = match (number, body) {
        (None, "[ ]") => Some(false),
        (None, "[x]" | "[X]") => Some(true),
        _ => None,
    };
    let todo = checkbox.or(box_only);
    let skipped = match (checkbox, box_only) {
        (Some(_), _) => 4,
        (None, Some(_)) => 3,
        _ => 0,
    };
    let hang = indent + marker + usize::from(!after.is_empty());
    let content = hang + skipped;
    Some(Item {
        indent,
        hang,
        content,
        number,
        todo,
    })
}

fn list(
    source: &str,
    lines: &[(usize, usize)],
    at: usize,
    item: Item,
    names: &Names,
) -> (Block, usize) {
    let first = text(source, lines[at]);
    let mut words = vec![first.get(item.content..).unwrap_or_default().to_owned()];
    let mut next = at + 1;
    while next < lines.len() {
        let line = text(source, lines[next]);
        let continues = !line.trim().is_empty()
            & (leading_spaces(line) >= item.hang)
            & list_item(line).is_none();
        if !continues {
            break;
        }
        words.push(line.trim_start().to_owned());
        next += 1;
    }
    let indent = (item.indent / 2).min(8) as u8;
    let kind = match (item.number, item.todo) {
        (Some(number), _) => Kind::Numbered { indent, number },
        (None, Some(done)) => Kind::Todo { indent, done },
        (None, None) => Kind::Bullet { indent },
    };
    (
        Block::new(kind, inline::parse(&words.join("\n"), names)),
        next,
    )
}

fn image(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("![")?.strip_suffix(')')?;
    let split = rest.find("](")?;
    let (alt, url) = (&rest[..split], &rest[split + 2..]);
    let one_image = !alt.contains(']') & !url.contains('(') & !url.contains(')');
    one_image.then_some((alt, url))
}

fn embedded(line: &str) -> Option<String> {
    let link = line.trim_end().strip_prefix('<')?.strip_suffix('>')?;
    ducklink::Link::parse(link).ok().map(|_| link.to_owned())
}

fn is_definition(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('[') else {
        return false;
    };
    rest.find("]:").is_some_and(|at| !rest[..at].contains('['))
}

fn paragraph(source: &str, lines: &[(usize, usize)], at: usize, names: &Names) -> (Block, usize) {
    let mut next = at + 1;
    while next < lines.len() {
        let line = text(source, lines[next]);
        let trimmed = line.trim_start();
        let ends = line.trim().is_empty()
            | fence(trimmed).is_some()
            | heading(trimmed).is_some()
            | trimmed.starts_with('>')
            | trimmed.starts_with("<details")
            | starts_table(source, lines, next)
            | is_divider(trimmed)
            | list_item(line).is_some();
        if ends {
            break;
        }
        next += 1;
    }
    let joined = (at..next)
        .map(|index| text(source, lines[index]).trim_start())
        .collect::<Vec<_>>()
        .join("\n");
    (
        Block::new(Kind::Paragraph, inline::parse(&joined, names)),
        next,
    )
}

fn canonical(block: &Block) -> String {
    let words = inline::write(&block.inline);
    match &block.kind {
        Kind::Title => format!("# {words}"),
        Kind::Heading(level) => format!("{} {words}", "#".repeat(*level as usize)),
        Kind::Paragraph => guarded(&words),
        Kind::Bullet { indent } => item(*indent, "- ", &words),
        Kind::Numbered { indent, number } => item(*indent, &format!("{number}. "), &words),
        Kind::Todo { indent, done } => {
            let marker = if *done { "- [x] " } else { "- [ ] " };
            item(*indent, marker, &words)
        }
        Kind::Quote => prefixed(&words),
        Kind::Callout(word) => format!("> [!{word}]\n{}", prefixed(&words)),
        Kind::Toggle { open } => {
            let opening = if *open { "<details open>" } else { "<details>" };
            let mut inner = String::new();
            write_blocks(&block.children, &mut inner);
            let body = match inner.is_empty() {
                true => String::new(),
                false => format!("\n{inner}\n"),
            };
            format!("{opening}\n<summary>{words}</summary>\n{body}\n</details>")
        }
        Kind::Code { lang } => {
            let longest = block
                .inline
                .text
                .lines()
                .map(|line| line.trim_start().bytes().take_while(|b| *b == b'`').count())
                .max()
                .unwrap_or(0);
            let fence = "`".repeat(longest.max(2) + 1);
            format!("{fence}{lang}\n{}\n{fence}", block.inline.text)
        }
        Kind::Divider => "---".to_owned(),
        Kind::Table { aligns } => table_markdown(&block.rows, aligns),
        Kind::Image { url } => format!("![{words}]({url})"),
        Kind::Raw => block.inline.text.clone(),
        Kind::Embed { link, .. } => format!("<{link}>"),
    }
}

fn guarded(words: &str) -> String {
    words
        .split('\n')
        .map(|line| {
            let trimmed = line.trim_start();
            let starts_a_block = trimmed.starts_with(['#', '>', '-', '+', '|', '=', '<'])
                | trimmed.starts_with("~~~")
                | list_item(trimmed).is_some();
            match (starts_a_block, list_item(trimmed)) {
                (true, Some(item)) if item.number.is_some() => {
                    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
                    format!("{}\\{}", &trimmed[..digits], &trimmed[digits..])
                }
                (true, _) => format!("\\{trimmed}"),
                (false, _) => trimmed.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn item(indent: u8, marker: &str, words: &str) -> String {
    let lead = "  ".repeat(indent as usize);
    let hang = " ".repeat(lead.len() + marker.len());
    let mut lines = words.split('\n');
    let mut out = format!("{lead}{marker}{}", lines.next().unwrap_or_default());
    for line in lines {
        out.push('\n');
        out.push_str(&hang);
        out.push_str(line);
    }
    out
}

fn prefixed(words: &str) -> String {
    words
        .split('\n')
        .map(|line| match line.is_empty() {
            true => ">".to_owned(),
            false => format!("> {line}"),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn table_markdown(rows: &[Vec<Inline>], aligns: &[String]) -> String {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let row = |cells: Vec<String>| format!("| {} |", cells.join(" | "));
    let written = |cells: &Vec<Inline>| {
        (0..columns)
            .map(|column| {
                cells
                    .get(column)
                    .map(|cell| inline::write(cell).replace('|', "\\|"))
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
    };
    let rule = (0..columns)
        .map(|column| {
            aligns
                .get(column)
                .filter(|align| !align.is_empty())
                .cloned()
                .unwrap_or_else(|| "---".to_owned())
        })
        .collect();
    let mut out = Vec::new();
    let header = rows.first().cloned().unwrap_or_default();
    out.push(row(written(&header)));
    out.push(row(rule));
    out.extend(rows.iter().skip(1).map(|cells| row(written(cells))));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use view::wire::Mark;

    const PAGE: &str = "# Pages launch\n\nA page is a **markdown** file in `files`.\nIt wraps.\n\n## This week\n- [x] Design board\n- [ ] Block editor\n  that wraps\n  1. nested\n\n> [!NOTE]\n> Type `/` for any block.\n\n<details>\n<summary>Why markdown</summary>\n\nEvery agent reads files.\n\n</details>\n\n- Toggles save as details\n* Callouts too\n\n> It has to feel like an editor.\n\n```markdown\n- [x] Design board\n```\n\n---\n\n| a | b |\n|:--|--:|\n| 1 | 2 \\| 3 |\n\n![a duck](duck.png)\n\n<div>html stays</div>\n\n[ref]: https://example.com\n\n\u{d55c}\u{ae00}\u{c740} \u{c870}\u{d569}\u{c774} \u{b05d}\u{b0a0} \u{b54c}\u{ae4c}\u{c9c0}.\n";

    fn names() -> Names {
        Names::new()
    }

    fn kinds(page: &Page) -> Vec<Kind> {
        page.blocks.iter().map(|block| block.kind.clone()).collect()
    }

    #[test]
    fn a_page_nobody_edited_writes_back_byte_for_byte() {
        let page = parse(PAGE, &names());
        assert_eq!(write(&page), PAGE);
        for odd in [
            "",
            "\n\n",
            "no newline at the end",
            "a\r\nb\r\n\r\n- c\r\n",
            "---\ntitle: x\n---\n\n# T\n",
        ] {
            assert_eq!(write(&parse(odd, &names())), odd, "{odd:?}");
        }
    }

    #[test]
    fn each_block_is_read_as_the_kind_it_is_written_as() {
        let page = parse(PAGE, &names());
        assert_eq!(
            kinds(&page),
            vec![
                Kind::Title,
                Kind::Paragraph,
                Kind::Heading(2),
                Kind::Todo {
                    indent: 0,
                    done: true
                },
                Kind::Todo {
                    indent: 0,
                    done: false
                },
                Kind::Numbered {
                    indent: 1,
                    number: 1
                },
                Kind::Callout("NOTE".into()),
                Kind::Toggle { open: false },
                Kind::Bullet { indent: 0 },
                Kind::Bullet { indent: 0 },
                Kind::Quote,
                Kind::Code {
                    lang: "markdown".into()
                },
                Kind::Divider,
                Kind::Table {
                    aligns: vec![":--".into(), "--:".into()]
                },
                Kind::Image {
                    url: "duck.png".into()
                },
                Kind::Raw,
                Kind::Raw,
                Kind::Paragraph,
            ]
        );
        assert_eq!(
            page.blocks[1].inline.text,
            "A page is a markdown file in files.\nIt wraps."
        );
        assert_eq!(page.blocks[4].inline.text, "Block editor\nthat wraps");
        assert_eq!(page.blocks[7].children.len(), 1);
        assert_eq!(page.blocks[13].rows[1][1].text, "2 | 3");
    }

    #[test]
    fn an_edited_block_is_written_canonically_and_its_neighbours_are_untouched() {
        let mut page = parse(PAGE, &names());
        page.blocks[1].inline.toggle(Mark::Emphasis, 0..1);
        page.blocks[4].kind = Kind::Todo {
            indent: 0,
            done: true,
        };
        let written = write(&page);
        assert!(
            written
                .contains("*A* page is a **markdown** file in `files`.\nIt wraps.\n\n## This week")
        );
        assert!(written.contains("- [x] Block editor\n      that wraps\n  1. nested"));
        let again = parse(&written, &names());
        assert_eq!(kinds(&again), kinds(&page));
    }

    #[test]
    fn every_kind_written_new_reads_back_as_itself() {
        let block = |kind: Kind, words: &str| Block::new(kind, Inline::plain(words));
        let mut toggle = block(Kind::Toggle { open: true }, "More");
        toggle.children = vec![block(Kind::Paragraph, "inside")];
        let mut table = block(
            Kind::Table {
                aligns: vec!["---".into(); 2],
            },
            "",
        );
        table.rows = vec![
            vec![Inline::plain("h1"), Inline::plain("h2")],
            vec![Inline::plain("a|b"), Inline::plain("c")],
        ];
        let page = Page {
            blocks: vec![
                block(Kind::Title, "Title"),
                block(
                    Kind::Paragraph,
                    "# not a heading\n1. not a list\n- nor this",
                ),
                block(Kind::Heading(3), "Third"),
                block(Kind::Bullet { indent: 0 }, "one"),
                block(Kind::Bullet { indent: 1 }, "two"),
                block(
                    Kind::Numbered {
                        indent: 0,
                        number: 1,
                    },
                    "first",
                ),
                block(
                    Kind::Todo {
                        indent: 0,
                        done: false,
                    },
                    "do",
                ),
                block(Kind::Paragraph, "after a list"),
                block(Kind::Quote, "said\nmore"),
                block(Kind::Callout("TIP".into()), "tip"),
                toggle,
                block(
                    Kind::Code {
                        lang: "rust".into(),
                    },
                    "fn x() {}\n```",
                ),
                block(Kind::Divider, ""),
                table,
                block(
                    Kind::Image {
                        url: "x.png".into(),
                    },
                    "alt",
                ),
                block(
                    Kind::Embed {
                        link: "duck://dognet-b5b6ea90/files/shared/design/x.grida/frame-1".into(),
                        show: pages::Show::Card,
                    },
                    "",
                ),
            ],
            ..Page::default()
        };
        let written = write(&page);
        let read = parse(&written, &names());
        assert_eq!(kinds(&read), kinds(&page), "{written}");
        let words = |page: &Page| {
            page.blocks
                .iter()
                .map(|block| block.inline.text.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(words(&read), words(&page), "{written}");
        assert_eq!(read.blocks[10].children[0].inline.text, "inside");
        assert_eq!(read.blocks[13].rows, page.blocks[13].rows);
        assert_eq!(write(&read), written);
    }
}
