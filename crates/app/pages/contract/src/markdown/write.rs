//! Pages blocks written as markdown: each kind in the form the reader reads back as itself, lists
//! by their indent, tables from their rows and cells, toggles with their blocks inside.
use super::Node;
use super::inline::write_inline;
use super::read::{list_marker, pairs};
use crate::Kind;

pub fn write(nodes: &[Node]) -> String {
    let mut out = String::new();
    let mut previous: Option<&Node> = None;
    let mut hangs: Vec<usize> = Vec::new();
    for node in nodes {
        let empty_paragraph = (node.kind == Kind::Paragraph) & node.text.trim().is_empty();
        if empty_paragraph {
            continue;
        }
        if let Some(previous) = previous {
            let both_lists = is_list(&previous.kind) & is_list(&node.kind);
            out.push_str(if both_lists { "\n" } else { "\n\n" });
        }
        out.push_str(&written(node, lead(&mut hangs, &node.kind)));
        previous = Some(node);
    }
    out
}

/// Whether a block is an item of a list, which is written as one with the items around it.
pub fn is_list(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Bullet { .. } | Kind::Numbered { .. } | Kind::Todo { .. }
    )
}

fn lead(hangs: &mut Vec<usize>, kind: &Kind) -> usize {
    let (indent, marker) = match kind {
        Kind::Bullet { indent } | Kind::Todo { indent } => (indent, 2),
        Kind::Numbered { indent, number } => (indent, number.to_string().len() + 2),
        _ => {
            hangs.clear();
            return 0;
        }
    };
    let depth = usize::from(*indent);
    hangs.truncate(depth);
    while hangs.len() < depth {
        hangs.push(hangs.last().map_or(2, |hang| hang + 2));
    }
    let lead = hangs.last().copied().unwrap_or(0);
    hangs.push(lead + marker);
    lead
}

fn written(node: &Node, lead: usize) -> String {
    let words = write_inline(&node.text, &node.marks);
    match &node.kind {
        Kind::Title => format!("# {words}"),
        Kind::Heading(level) => format!("{} {words}", "#".repeat(*level as usize)),
        Kind::Paragraph | Kind::Row | Kind::Cell => guarded(&words),
        Kind::Bullet { .. } => item(lead, "- ", &words),
        Kind::Numbered { number, .. } => item(lead, &format!("{number}. "), &words),
        Kind::Todo { .. } => {
            let marker = if node.checked { "- [x] " } else { "- [ ] " };
            item(lead, marker, &words)
        }
        Kind::Quote => prefixed(&words),
        Kind::Callout(word) => format!("> [!{word}]\n{}", prefixed(&words)),
        Kind::Toggle { open } => {
            let opening = if *open { "<details open>" } else { "<details>" };
            let inner = write(&node.children);
            let body = match inner.is_empty() {
                true => String::new(),
                false => format!("\n{inner}\n"),
            };
            format!("{opening}\n<summary>{words}</summary>\n{body}\n</details>")
        }
        Kind::Code { lang } => {
            let longest = (node.text.lines())
                .map(|line| line.trim_start().bytes().take_while(|b| *b == b'`').count())
                .max()
                .unwrap_or(0);
            let fence = "`".repeat(longest.max(2) + 1);
            format!("{fence}{lang}\n{}\n{fence}", node.text)
        }
        Kind::Divider => "---".to_owned(),
        Kind::Table { aligns } | Kind::SizedTable { aligns, .. } => table(&node.children, aligns),
        Kind::Image { url } => format!("![{words}]({})", address(url)),
        Kind::Raw => node.text.clone(),
        Kind::Embed { link, .. } => format!("<{link}>"),
    }
}

/// An image's address as it reads back: as it is, or with a backslash before each parenthesis and
/// each backslash where its parentheses do not pair.
fn address(url: &str) -> String {
    let reads_back = !url.contains('\\') & pairs(url);
    match reads_back {
        true => url.to_owned(),
        false => (url.chars())
            .flat_map(|sign| {
                let guard = matches!(sign, '(' | ')' | '\\').then_some('\\');
                guard.into_iter().chain([sign])
            })
            .collect(),
    }
}

fn guarded(words: &str) -> String {
    words
        .split('\n')
        .map(|line| {
            let trimmed = line.trim_start();
            let marker = list_marker(trimmed);
            let starts_a_block = trimmed.starts_with(['#', '>', '-', '+', '|', '=', '<'])
                | trimmed.starts_with("~~~")
                | marker.is_some();
            match (starts_a_block, marker) {
                (true, Some(Some(_))) => {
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

fn item(lead: usize, marker: &str, words: &str) -> String {
    let hang = " ".repeat(lead + marker.len());
    let lead = " ".repeat(lead);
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

fn table(rows: &[Node], aligns: &[String]) -> String {
    let columns = (rows.iter())
        .map(|row| row.children.len())
        .max()
        .unwrap_or(1)
        .max(1);
    let row = |cells: Vec<String>| format!("| {} |", cells.join(" | "));
    let written = |row: Option<&Node>| {
        (0..columns)
            .map(|column| {
                row.and_then(|row| row.children.get(column))
                    .map(|cell| write_inline(&cell.text, &cell.marks).replace('|', "\\|"))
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
    let mut out = vec![row(written(rows.first())), row(rule)];
    out.extend(rows.iter().skip(1).map(|each| row(written(Some(each)))));
    out.join("\n")
}
