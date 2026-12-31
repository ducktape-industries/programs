//! Markdown read as pages blocks: headings, lists with their sub-lists, to-dos, quotes, callouts,
//! toggles, fenced code, tables, images, embeds, dividers, raw HTML and paragraphs.
use super::inline::read_inline;
use super::{Names, Node};
use crate::{Kind, Show};

pub fn read(source: &str, names: &Names) -> Vec<Node> {
    let lines = lines(source);
    read_blocks(source, &lines, names, true)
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

fn is_blank(source: &str, line: (usize, usize)) -> bool {
    text(source, line).trim().is_empty()
}

fn read_blocks(
    source: &str,
    lines: &[(usize, usize)],
    names: &Names,
    page_start: bool,
) -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        if is_blank(source, lines[at]) {
            at += 1;
            continue;
        }
        let first = page_start & nodes.is_empty();
        let (read, next) = read_block(source, lines, at, names, first);
        nodes.extend(read);
        at = next;
    }
    nodes
}

fn read_block(
    source: &str,
    lines: &[(usize, usize)],
    at: usize,
    names: &Names,
    first: bool,
) -> (Vec<Node>, usize) {
    let line = text(source, lines[at]);
    let trimmed = line.trim_start();
    let item = list_item(line);
    let indented_code = (leading_spaces(line) >= 4) & item.is_none();
    let front_matter = (first & (line == "---"))
        .then(|| (at + 1..lines.len()).find(|index| text(source, lines[*index]) == "---"))
        .flatten();
    if let Some(end) = front_matter {
        return (vec![raw(source, lines, at, end + 1)], end + 1);
    }
    if indented_code {
        return one(paragraph(source, lines, at, names));
    }
    if let Some(fence) = fence(trimmed) {
        return one(code(source, lines, at, fence, leading_spaces(line)));
    }
    if let Some((level, words)) = heading(trimmed) {
        let node = Node::new(Kind::Heading(level), read_inline(words, names));
        return (vec![node], at + 1);
    }
    if is_divider(trimmed) {
        return (vec![Node::empty(Kind::Divider)], at + 1);
    }
    if trimmed.starts_with("<details") {
        return one(toggle(source, lines, at, names));
    }
    if trimmed.starts_with('>') {
        return one(quote(source, lines, at, names));
    }
    if starts_table(source, lines, at) {
        return one(table(source, lines, at, names));
    }
    if item.is_some() {
        return list(source, lines, at, names);
    }
    if let Some((alt, url)) = image(trimmed) {
        let node = Node::new(Kind::Image { url }, read_inline(alt, names));
        return (vec![node], at + 1);
    }
    if let Some(link) = embedded(trimmed) {
        let kind = Kind::Embed {
            link,
            show: Show::Card,
        };
        return (vec![Node::empty(kind)], at + 1);
    }
    let mention = trimmed.starts_with("<@");
    let html = trimmed.starts_with('<') & !mention;
    let definition = is_definition(trimmed);
    if html | definition {
        let end = (at..lines.len())
            .find(|index| is_blank(source, lines[*index]))
            .unwrap_or(lines.len());
        return (vec![raw(source, lines, at, end)], end);
    }
    one(paragraph(source, lines, at, names))
}

fn one((node, next): (Node, usize)) -> (Vec<Node>, usize) {
    (vec![node], next)
}

fn raw(source: &str, lines: &[(usize, usize)], from: usize, to: usize) -> Node {
    let joined = (from..to)
        .map(|index| text(source, lines[index]))
        .collect::<Vec<_>>()
        .join("\n");
    Node::new(Kind::Raw, (joined, Vec::new()))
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
) -> (Node, usize) {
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
    (Node::new(kind, (body, Vec::new())), next)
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

fn toggle(source: &str, lines: &[(usize, usize)], at: usize, names: &Names) -> (Node, usize) {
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
    let open = opening.contains(" open");
    let mut node = Node::new(Kind::Toggle { open }, read_inline(words.trim(), names));
    node.children = read_blocks(source, &lines[summary + 1..close], names, false);
    (node, close + 1)
}

fn quote(source: &str, lines: &[(usize, usize)], at: usize, names: &Names) -> (Node, usize) {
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
    (Node::new(kind, read_inline(&body.join("\n"), names)), end)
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

fn table(source: &str, lines: &[(usize, usize)], at: usize, names: &Names) -> (Node, usize) {
    let end = (at + 2..lines.len())
        .find(|index| !text(source, lines[*index]).trim_start().starts_with('|'))
        .unwrap_or(lines.len());
    let aligns = cells(text(source, lines[at + 1]));
    let rows = std::iter::once(at)
        .chain(at + 2..end)
        .map(|index| {
            let mut row = Node::empty(Kind::Row);
            row.children = cells(text(source, lines[index]))
                .iter()
                .map(|cell| Node::new(Kind::Cell, read_inline(&cell.replace("\\|", "|"), names)))
                .collect();
            row
        })
        .collect();
    let mut node = Node::empty(Kind::Table { aligns });
    node.children = rows;
    (node, end)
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

pub fn list_marker(line: &str) -> Option<Option<u32>> {
    list_item(line).map(|item| item.number)
}

fn list(source: &str, lines: &[(usize, usize)], at: usize, names: &Names) -> (Vec<Node>, usize) {
    let mut nodes = Vec::new();
    let mut open_items: Vec<usize> = Vec::new();
    let mut at = at;
    while let Some(item) = lines
        .get(at)
        .and_then(|line| list_item(text(source, *line)))
    {
        while open_items
            .last()
            .is_some_and(|parent| item.indent <= *parent)
        {
            open_items.pop();
        }
        let depth = u8::try_from(open_items.len()).unwrap_or(u8::MAX);
        open_items.push(item.indent);
        let (node, next) = list_entry(source, lines, at, item, depth, names);
        nodes.push(node);
        let following = (next..lines.len()).find(|index| !is_blank(source, lines[*index]));
        let goes_on = following
            .filter(|index| list_item(text(source, lines[*index])).is_some())
            .is_some();
        at = match (goes_on, following) {
            (true, Some(index)) => index,
            _ => next,
        };
        if !goes_on {
            break;
        }
    }
    (nodes, at)
}

fn list_entry(
    source: &str,
    lines: &[(usize, usize)],
    at: usize,
    item: Item,
    indent: u8,
    names: &Names,
) -> (Node, usize) {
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
    let kind = match (item.number, item.todo) {
        (Some(number), _) => Kind::Numbered { indent, number },
        (None, Some(_)) => Kind::Todo { indent },
        (None, None) => Kind::Bullet { indent },
    };
    let mut node = Node::new(kind, read_inline(&words.join("\n"), names));
    node.checked = item.todo.unwrap_or(false);
    (node, next)
}

/// The line's one image: its words, whose brackets pair, and its address, whose parentheses pair or
/// stand behind a backslash.
fn image(line: &str) -> Option<(&str, String)> {
    let rest = line.strip_prefix("![")?.strip_suffix(')')?;
    let mut open = 0_usize;
    for (at, sign) in unescaped(rest) {
        let address = rest[at..].strip_prefix("](");
        let address = address.filter(|address| (open == 0) & pairs(address));
        if let Some(address) = address {
            return Some((&rest[..at], address_of(address)));
        }
        match sign {
            '[' => open += 1,
            ']' => open = open.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn unescaped(text: &str) -> impl Iterator<Item = (usize, char)> {
    let mut is_escaped = false;
    text.char_indices().filter(move |(_, sign)| {
        let escapes = !is_escaped & (*sign == '\\');
        let is_plain = !is_escaped & !escapes;
        is_escaped = escapes;
        is_plain
    })
}

/// Whether every parenthesis of `text` closes or is closed.
pub(super) fn pairs(text: &str) -> bool {
    let mut open = 0_usize;
    for (_, sign) in unescaped(text) {
        match sign {
            '(' => open += 1,
            ')' if open == 0 => return false,
            ')' => open -= 1,
            _ => {}
        }
    }
    open == 0
}

fn address_of(written: &str) -> String {
    let mut address = String::with_capacity(written.len());
    let mut signs = written.chars().peekable();
    while let Some(sign) = signs.next() {
        let behind = |next: &char| (sign == '\\') & matches!(next, '(' | ')' | '\\');
        address.push(signs.next_if(behind).unwrap_or(sign));
    }
    address
}

fn embedded(line: &str) -> Option<String> {
    let link = line.trim_end().strip_prefix('<')?.strip_suffix('>')?;
    let link = typed_link::address(link);
    let is_a_card = is_of_the_web(&link) | ducklink::Link::parse(&link).is_ok();
    is_a_card.then_some(link)
}

fn is_of_the_web(link: &str) -> bool {
    let place = link.strip_prefix("https://").unwrap_or_default();
    !place.is_empty() & !link.contains([' ', '<', '>'])
}

fn is_definition(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('[') else {
        return false;
    };
    rest.find("]:").is_some_and(|at| !rest[..at].contains('['))
}

fn paragraph(source: &str, lines: &[(usize, usize)], at: usize, names: &Names) -> (Node, usize) {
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
        Node::new(Kind::Paragraph, read_inline(&joined, names)),
        next,
    )
}
