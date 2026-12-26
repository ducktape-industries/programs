//! `read`, `write` and `edit`: a text numbered as Claude Code's Read gives it, an image as its bytes,
//! a PDF as its text or one page drawn. A change lands whole, and of two calls changing one file at
//! once the second is refused, since an edit writes back the text it read.
use std::path::{Component, Path, PathBuf};

use abi::role::halo::{Contents, Ended, Lock, LockAsk};
use contract::{Edited, Written};
use program::Ctx;

use crate::answer::{Refused, Whole};
use crate::hosted::{self, Shell};
use crate::long::{self, PART};

pub(crate) fn image(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

/// What a read of a text comes to.
pub(crate) enum Rows<'a> {
    /// The rows asked for, or as many of them as one answer holds and where the next begin.
    Said(String),
    /// The first line asked for, too long for any answer to hold whole.
    Cut { number: usize, line: &'a str },
}

fn row(number: usize, line: &str) -> String {
    format!("{number:>6}\t{line}\n")
}

pub(crate) fn numbered(text: &str, offset: Option<u64>, limit: Option<u64>) -> Rows<'_> {
    let first = offset.unwrap_or(1).max(1);
    let skipped = usize::try_from(first - 1).unwrap_or(usize::MAX);
    let lines = text.lines().enumerate().skip(skipped);
    let limit = limit.map_or(usize::MAX, |limit| {
        usize::try_from(limit).unwrap_or(usize::MAX)
    });
    let mut said = String::new();
    for (index, line) in lines.take(limit) {
        let number = index + 1;
        let row = row(number, line);
        let fits = said.len() + row.len() <= PART;
        if fits {
            said.push_str(&row);
            continue;
        }
        if said.is_empty() {
            return Rows::Cut { number, line };
        }
        said.push_str(&format!(
            "[the file goes on: read it on from offset {number}]\n"
        ));
        return Rows::Said(said);
    }
    Rows::Said(said)
}

pub(crate) fn parts_of(line: &str) -> Vec<&str> {
    let room = PART - row(1, "").len();
    let mut rest = line;
    let mut parts = Vec::new();
    while !rest.is_empty() {
        let (part, after) = rest.split_at(rest.floor_char_boundary(room));
        parts.push(part);
        rest = after;
    }
    parts
}

pub(crate) fn cut(
    (number, line): (usize, &str),
    first: &str,
    kept: Result<String, Refused>,
) -> String {
    let start = row(number, first);
    let rest = match kept {
        Ok(at) => format!("all of it is at {at}, a part a line, where read goes on from offset 2"),
        Err(refused) => format!("the rest is in no file: {}", refused.error),
    };
    let (bytes, next) = (line.len(), number + 1);
    format!(
        "{start}[line {number} is {bytes} bytes and this is its start: {rest}. The line after it is at offset {next} of this file]\n"
    )
}

fn utf8(path: &str, bytes: Vec<u8>) -> Result<String, Refused> {
    String::from_utf8(bytes).map_err(|_| {
        Refused::new(
            415,
            format!("{path} is neither UTF-8 text, a png, jpeg, gif or webp image, nor a PDF"),
        )
    })
}

async fn read_file(ctx: &Ctx, shell: &Shell, path: String) -> Result<Contents, Refused> {
    hosted::workdir(ctx, &shell.read(path)).await
}

async fn ran(ctx: &Ctx, shell: &Shell, tool: &str, args: &[&str]) -> Result<Vec<u8>, Refused> {
    let argv = std::iter::once(tool)
        .chain(args.iter().copied())
        .map(str::to_owned)
        .collect();
    let ended: Ended = hosted::process(ctx, &shell.run(argv)).await?;
    match ended.exit_code {
        Some(0) => Ok(ended.stdout),
        code => Err(Refused::new(
            500,
            format!(
                "{tool} failed ({code:?}): {}",
                String::from_utf8_lossy(&ended.stderr).trim()
            ),
        )),
    }
}

pub(crate) fn pages_of(text: &str) -> String {
    let pages: Vec<String> = text
        .split('\u{c}')
        .enumerate()
        .filter(|(_, page)| !page.trim().is_empty())
        .map(|(index, page)| format!("--- page {} ---\n{page}", index + 1))
        .collect();
    pages.join("\n")
}

async fn pdf(
    ctx: &Ctx,
    shell: &Shell,
    call: u64,
    path: &str,
    page: Option<u32>,
) -> Result<Whole, Refused> {
    let Some(page) = page else {
        let text = ran(ctx, shell, "pdftotext", &["-layout", path, "-"]).await?;
        let pages = pages_of(&String::from_utf8_lossy(&text));
        return long::text(ctx, shell, &format!("{call}-pdf.txt"), pages).await;
    };
    let number = page.to_string();
    let args = ["-png", "-singlefile", "-f", &number, "-l", &number, path];
    let drawn = ran(ctx, shell, "pdftoppm", &args).await?;
    Ok(Whole::bytes("image/png", drawn))
}

pub(crate) async fn read(
    ctx: &Ctx,
    shell: &Shell,
    call: u64,
    path: String,
    (offset, limit): (Option<u64>, Option<u64>),
    pages: Option<u32>,
) -> Result<Whole, Refused> {
    let Contents { path, bytes } = read_file(ctx, shell, path).await?;
    if let Some(media) = image(&bytes) {
        return Ok(Whole::bytes(media, bytes));
    }
    if bytes.starts_with(b"%PDF-") {
        return pdf(ctx, shell, call, &path, pages).await;
    }
    if pages.is_some() {
        return Err(Refused::new(
            400,
            format!("pages reads a PDF, and {path} is none"),
        ));
    }
    let text = utf8(&path, bytes)?;
    let (number, line) = match numbered(&text, offset, limit) {
        Rows::Said(rows) => return Ok(Whole::text(rows)),
        Rows::Cut { number, line } => (number, line),
    };
    let parts = parts_of(line);
    let name = format!("{call}-line-{number}.txt");
    let kept = long::kept(ctx, shell, &name, parts.join("\n").into_bytes()).await;
    Ok(Whole::text(cut((number, line), parts[0], kept)))
}

pub(crate) async fn write(
    ctx: &Ctx,
    shell: &Shell,
    path: String,
    content: String,
) -> Result<Whole, Refused> {
    let there = read_file(ctx, shell, path.clone()).await;
    let written = written(ctx, shell, path, content);
    match there {
        Ok(Contents { path, .. }) => alone(ctx, &path, written).await,
        Err(_) => written.await,
    }
}

async fn written(
    ctx: &Ctx,
    shell: &Shell,
    path: String,
    content: String,
) -> Result<Whole, Refused> {
    let size = content.len() as u64;
    let write = shell.write(path, content.into_bytes());
    let path: String = hosted::workdir(ctx, &write).await?;
    Ok(Whole::json(&Written { path, size }))
}

fn without_dots(path: &str) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in Path::new(path).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                plain.pop();
            }
            part => plain.push(part),
        }
    }
    plain
}

async fn alone(
    ctx: &Ctx,
    path: &str,
    change: impl Future<Output = Result<Whole, Refused>>,
) -> Result<Whole, Refused> {
    let name = without_dots(path).display().to_string().into_bytes();
    let take = LockAsk::Take { name: name.clone() };
    let lock: Result<Lock, Refused> = hosted::lock(ctx, &take).await;
    if let Ok(Lock::Busy) = lock {
        return Err(Refused::new(
            409,
            format!(
                "another call is changing {path}, so this one changed nothing: send it again once that one has answered"
            ),
        ));
    }
    let changed = change.await;
    let _: Result<(), Refused> = hosted::lock(ctx, &LockAsk::Release { name }).await;
    changed
}

pub(crate) fn edited(
    path: &str,
    text: &str,
    old: &str,
    new: &str,
    all: bool,
) -> Result<(String, usize), Refused> {
    if old.is_empty() {
        return Err(Refused::new(400, "old is empty: name the text to replace"));
    }
    if old == new {
        return Err(Refused::new(400, "old and new are the same text"));
    }
    let found = text.matches(old).count();
    let replaced = match (found, all) {
        (0, _) => return Err(Refused::new(409, format!("old is not in {path}"))),
        (1, _) | (_, true) => found,
        (found, false) => {
            return Err(Refused::new(
                409,
                format!(
                    "old occurs {found} times in {path}: give more of the text around it, or all"
                ),
            ));
        }
    };
    Ok((text.replace(old, new), replaced))
}

pub(crate) struct Edit<'a> {
    pub(crate) old: &'a str,
    pub(crate) new: &'a str,
    pub(crate) all: bool,
}

pub(crate) async fn edit(
    ctx: &Ctx,
    shell: &Shell,
    path: String,
    edit: &Edit<'_>,
) -> Result<Whole, Refused> {
    let Contents { path, .. } = read_file(ctx, shell, path).await?;
    alone(ctx, &path, landed(ctx, shell, path.clone(), edit)).await
}

async fn landed(
    ctx: &Ctx,
    shell: &Shell,
    path: String,
    &Edit { old, new, all }: &Edit<'_>,
) -> Result<Whole, Refused> {
    let Contents { path, bytes } = read_file(ctx, shell, path).await?;
    let text = utf8(&path, bytes)?;
    let (text, replaced) = edited(&path, &text, old, new, all)?;
    let write = shell.write(path.clone(), text.into_bytes());
    let path: String = hosted::workdir(ctx, &write).await?;
    let replaced = replaced as u64;
    Ok(Whole::json(&Edited { path, replaced }))
}
