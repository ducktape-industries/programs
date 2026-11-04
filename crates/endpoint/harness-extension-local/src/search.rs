//! `grep` and `glob` as ripgrep answers them: the files the host's walk lists (it honours
//! .gitignore and skips hidden files), each read and matched here, the lines printed as ripgrep's
//! standard and summary printers print them.
use abi::role::egress::{Contents, Found, Walked, WorkdirAsk};
use program::Ctx;
use regex::{Regex, RegexBuilder};
use serde::Deserialize;

use crate::answer::{Refused, Whole};
use crate::hosted;

const WALK_PAGE: u64 = 1000;

async fn walked(
    ctx: &Ctx,
    path: Option<String>,
    glob: Option<String>,
) -> Result<Vec<Found>, Refused> {
    let mut files = Vec::new();
    let mut after = None;
    loop {
        let walk = WorkdirAsk::Walk {
            path: path.clone(),
            glob: glob.clone(),
            after,
            limit: WALK_PAGE,
        };
        let page: Walked = hosted::workdir(ctx, &walk).await?;
        files.extend(page.files);
        let Some(next) = page.next else {
            return Ok(files);
        };
        after = Some(next);
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GrepArgs {
    pattern: String,
    path: Option<String>,
    glob: Option<String>,
    ignore_case: Option<bool>,
    output_mode: Option<String>,
    before: Option<usize>,
    after: Option<usize>,
    context: Option<usize>,
    multiline: Option<bool>,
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

pub(crate) async fn grep(ctx: &Ctx, args: GrepArgs) -> Result<Whole, Refused> {
    let mode = mode_of(args.output_mode.as_deref())?;
    let multiline = args.multiline.unwrap_or(false);
    let regex = RegexBuilder::new(&args.pattern)
        .case_insensitive(args.ignore_case.unwrap_or(false))
        .multi_line(true)
        .dot_matches_new_line(multiline)
        .build()
        .map_err(|error| Refused::new(400, format!("pattern {:?}: {error}", args.pattern)))?;
    let context = args.context.unwrap_or(0);
    let around = Around {
        before: args.before.unwrap_or(context),
        after: args.after.unwrap_or(context),
    };
    let files = walked(ctx, args.path, args.glob).await?;
    let mut out = String::new();
    let mut grouped = false;
    for file in files {
        let read = WorkdirAsk::Read {
            path: file.path.clone(),
        };
        let Ok(Contents { bytes, .. }) = hosted::workdir::<Contents>(ctx, &read).await else {
            continue;
        };
        let lines = matched_lines(&searched(&bytes), &regex, multiline);
        let count = lines.iter().filter(|(_, matched)| *matched).count();
        if count == 0 {
            continue;
        }
        match mode {
            Mode::Content => printed(&file.path, &lines, around, &mut out, &mut grouped),
            Mode::Files => out.push_str(&format!("{}\n", file.path)),
            Mode::Count => out.push_str(&format!("{}:{count}\n", file.path)),
        }
    }
    Ok(Whole::text(match out.is_empty() {
        true => "no matches".to_owned(),
        false => out,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GlobArgs {
    pattern: String,
    path: Option<String>,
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

pub(crate) async fn glob(ctx: &Ctx, args: GlobArgs) -> Result<Whole, Refused> {
    let files = walked(ctx, args.path, Some(args.pattern)).await?;
    Ok(Whole::text(listed(files)))
}
