//! `grep` and `glob` as ripgrep answers them: the files the host's walk lists (it honours
//! .gitignore and skips hidden files), read many at once and matched here, the lines printed as
//! ripgrep's standard and summary printers print them.
use abi::role::halo::{Contents, Found, Walked};
use program::Ctx;
use regex::{Regex, RegexBuilder};

use crate::answer::{Refused, Whole};
use crate::hosted::{self, Shell};
use crate::long;
use crate::many::Unread;

const WALK_PAGE: u64 = 100_000;

async fn walked(
    ctx: &Ctx,
    shell: &Shell,
    path: Option<String>,
    glob: Option<String>,
) -> Result<Vec<Found>, Refused> {
    let mut files = Vec::new();
    let mut after = None;
    loop {
        let walk = shell.walk(path.clone(), glob.clone(), after, WALK_PAGE);
        let page: Walked = hosted::workdir(ctx, &walk).await?;
        files.extend(page.files);
        let Some(next) = page.next else {
            return Ok(files);
        };
        after = Some(next);
    }
}

pub(crate) struct Grep {
    pub(crate) pattern: String,
    pub(crate) path: Option<String>,
    pub(crate) glob: Option<String>,
    pub(crate) ignore_case: bool,
    pub(crate) output_mode: Option<String>,
    pub(crate) before: Option<u64>,
    pub(crate) after: Option<u64>,
    pub(crate) context: Option<u64>,
    pub(crate) multiline: bool,
}

fn lines(count: Option<u64>) -> Option<usize> {
    count.map(|count| usize::try_from(count).unwrap_or(usize::MAX))
}

/// What grep prints: the lines, the files that match, or each file's count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Content,
    Files,
    Count,
}

/// How grep prints its content: the lines kept around each match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Around {
    pub(crate) before: usize,
    pub(crate) after: usize,
}

pub(crate) fn mode_of(asked: Option<&str>) -> Result<Mode, Refused> {
    match asked {
        None | Some("files_with_matches") => Ok(Mode::Files),
        Some("content") => Ok(Mode::Content),
        Some("count") => Ok(Mode::Count),
        Some(other) => Err(Refused::new(
            400,
            format!("output_mode is {other:?}: content, files_with_matches or count"),
        )),
    }
}

fn searched(bytes: &[u8]) -> String {
    let binary = bytes.iter().position(|byte| *byte == 0);
    let kept = match binary {
        Some(at) => {
            let line = bytes[..at].iter().rposition(|byte| *byte == b'\n');
            &bytes[..line.map_or(0, |line| line + 1)]
        }
        None => bytes,
    };
    String::from_utf8_lossy(kept).into_owned()
}

pub(crate) fn matched_lines(text: &str, regex: &Regex, multiline: bool) -> Vec<(String, bool)> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let bare = |line: &str| line.strip_suffix('\n').unwrap_or(line).to_owned();
    if !multiline {
        return lines
            .iter()
            .map(|line| {
                let bare = bare(line);
                let matched = regex.is_match(&bare);
                (bare, matched)
            })
            .collect();
    }
    let mut starts = Vec::with_capacity(lines.len());
    let mut at = 0;
    for line in &lines {
        starts.push(at);
        at += line.len();
    }
    let line_of = |offset: usize| {
        starts
            .partition_point(|start| *start <= offset)
            .saturating_sub(1)
    };
    let mut matched = vec![false; lines.len()];
    for found in regex.find_iter(text) {
        let first = line_of(found.start());
        let last = line_of(found.end().saturating_sub(1).max(found.start()));
        for line in matched.iter_mut().take(last + 1).skip(first) {
            *line = true;
        }
    }
    lines.iter().map(|line| bare(line)).zip(matched).collect()
}

pub(crate) fn printed(
    path: &str,
    lines: &[(String, bool)],
    around: Around,
    out: &mut String,
    grouped: &mut bool,
) {
    let count = lines.len();
    let near = |index: usize| {
        let from = index.saturating_sub(around.after);
        let to = (index + around.before).min(count.saturating_sub(1));
        lines[from..=to].iter().any(|(_, matched)| *matched)
    };
    let contexted = around.before + around.after > 0;
    let mut last = None;
    for (index, (line, matched)) in lines.iter().enumerate() {
        let shown = *matched || (contexted && near(index));
        if !shown {
            continue;
        }
        let gap = last.is_none_or(|last: usize| last + 1 != index);
        let separated = contexted && gap && *grouped;
        if separated {
            out.push_str("--\n");
        }
        let mark = match matched {
            true => ':',
            false => '-',
        };
        out.push_str(&format!("{path}{mark}{}{mark}{line}\n", index + 1));
        last = Some(index);
        *grouped = true;
    }
}

pub(crate) async fn grep(
    ctx: &Ctx,
    shell: &Shell,
    call: u64,
    args: Grep,
) -> Result<Whole, Refused> {
    let mode = mode_of(args.output_mode.as_deref())?;
    let multiline = args.multiline;
    let regex = RegexBuilder::new(&args.pattern)
        .case_insensitive(args.ignore_case)
        .multi_line(true)
        .dot_matches_new_line(multiline)
        .build()
        .map_err(|error| Refused::new(400, format!("pattern {:?}: {error}", args.pattern)))?;
    let context = lines(args.context).unwrap_or(0);
    let around = Around {
        before: lines(args.before).unwrap_or(context),
        after: lines(args.after).unwrap_or(context),
    };
    let files = walked(ctx, shell, args.path, args.glob).await?;
    let mut out = String::new();
    let mut grouped = false;
    let mut unread = Unread::of(call, files.into_iter().map(|file| file.path).collect());
    while let Some(files) = unread.next(ctx, shell).await? {
        for Contents { path, bytes } in files {
            let lines = matched_lines(&searched(&bytes), &regex, multiline);
            let count = lines.iter().filter(|(_, matched)| *matched).count();
            if count == 0 {
                continue;
            }
            match mode {
                Mode::Content => printed(&path, &lines, around, &mut out, &mut grouped),
                Mode::Files => out.push_str(&format!("{path}\n")),
                Mode::Count => out.push_str(&format!("{path}:{count}\n")),
            }
        }
    }
    let said = match out.is_empty() {
        true => "no matches".to_owned(),
        false => out,
    };
    long::text(ctx, shell, &format!("{call}-grep.txt"), said).await
}

pub(crate) fn listed(mut files: Vec<Found>) -> String {
    files.sort_by(|a, b| {
        b.modified_ms
            .cmp(&a.modified_ms)
            .then_with(|| a.path.cmp(&b.path))
    });
    let listed: Vec<String> = files.into_iter().map(|file| file.path).collect();
    match listed.is_empty() {
        true => "no files".to_owned(),
        false => listed.join("\n"),
    }
}

pub(crate) async fn glob(
    ctx: &Ctx,
    shell: &Shell,
    call: u64,
    pattern: String,
    path: Option<String>,
) -> Result<Whole, Refused> {
    let files = walked(ctx, shell, path, Some(pattern)).await?;
    long::text(ctx, shell, &format!("{call}-glob.txt"), listed(files)).await
}
