//! `read`, `write` and `edit`: a file's text with line numbers as Claude Code's Read gives it, an
//! image as its own bytes, a PDF as its text page by page or one page drawn; a write or an edit
//! lands whole.
use abi::role::egress::{Contents, Ended, ProcessAsk, WorkdirAsk};
use program::Ctx;
use serde::Deserialize;
use serde_json::json;

use crate::answer::{Refused, Whole};
use crate::hosted;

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

pub(crate) fn numbered(text: &str, offset: Option<usize>, limit: Option<usize>) -> String {
    let first = offset.unwrap_or(1).max(1);
    let lines = text.lines().enumerate().skip(first - 1);
    let taken = lines.take(limit.unwrap_or(usize::MAX));
    let mut said = String::new();
    for (index, line) in taken {
        said.push_str(&format!("{:>6}\t{line}\n", index + 1));
    }
    said
}

fn utf8(path: &str, bytes: Vec<u8>) -> Result<String, Refused> {
    String::from_utf8(bytes).map_err(|_| {
        Refused::new(
            415,
            format!("{path} is neither UTF-8 text, a png, jpeg, gif or webp image, nor a PDF"),
        )
    })
}

async fn read_file(ctx: &Ctx, path: String) -> Result<Contents, Refused> {
    hosted::workdir(ctx, &WorkdirAsk::Read { path }).await
}

async fn ran(ctx: &Ctx, tool: &str, args: &[&str]) -> Result<Vec<u8>, Refused> {
    let argv = std::iter::once(tool)
        .chain(args.iter().copied())
        .map(str::to_owned)
        .collect();
    let ended: Ended = hosted::process(ctx, &ProcessAsk::Run { argv }).await?;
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

async fn pdf(ctx: &Ctx, path: &str, page: Option<u32>) -> Result<Whole, Refused> {
    let Some(page) = page else {
        let text = ran(ctx, "pdftotext", &["-layout", path, "-"]).await?;
        return Ok(Whole::text(pages_of(&String::from_utf8_lossy(&text))));
    };
    let number = page.to_string();
    let args = ["-png", "-singlefile", "-f", &number, "-l", &number, path];
    let drawn = ran(ctx, "pdftoppm", &args).await?;
    Ok(Whole::bytes("image/png", drawn))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReadArgs {
    path: String,
    offset: Option<usize>,
    limit: Option<usize>,
    pages: Option<u32>,
}

pub(crate) async fn read(ctx: &Ctx, args: ReadArgs) -> Result<Whole, Refused> {
    let Contents { path, bytes } = read_file(ctx, args.path).await?;
    if let Some(media) = image(&bytes) {
        return Ok(Whole::bytes(media, bytes));
    }
    if bytes.starts_with(b"%PDF-") {
        return pdf(ctx, &path, args.pages).await;
    }
    if args.pages.is_some() {
        return Err(Refused::new(
            400,
            format!("pages reads a PDF, and {path} is none"),
        ));
    }
    let text = utf8(&path, bytes)?;
    Ok(Whole::text(numbered(&text, args.offset, args.limit)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WriteArgs {
    path: String,
    content: String,
}

pub(crate) async fn write(ctx: &Ctx, args: WriteArgs) -> Result<Whole, Refused> {
    let size = args.content.len();
    let write = WorkdirAsk::Write {
        path: args.path,
        bytes: args.content.into_bytes(),
    };
    let path: String = hosted::workdir(ctx, &write).await?;
    Ok(Whole::json(&json!({ "path": path, "size": size })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EditArgs {
    path: String,
    old: String,
    new: String,
    all: Option<bool>,
}

pub(crate) fn edited(path: &str, text: &str, args: &EditArgs) -> Result<(String, usize), Refused> {
    if args.old.is_empty() {
        return Err(Refused::new(400, "old is empty: name the text to replace"));
    }
    if args.old == args.new {
        return Err(Refused::new(400, "old and new are the same text"));
    }
    let found = text.matches(&args.old).count();
    let all = args.all.unwrap_or(false);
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
    Ok((text.replace(&args.old, &args.new), replaced))
}

pub(crate) async fn edit(ctx: &Ctx, args: EditArgs) -> Result<Whole, Refused> {
    let Contents { path, bytes } = read_file(ctx, args.path.clone()).await?;
    let text = utf8(&path, bytes)?;
    let (text, replaced) = edited(&path, &text, &args)?;
    let write = WorkdirAsk::Write {
        path: path.clone(),
        bytes: text.into_bytes(),
    };
    let path: String = hosted::workdir(ctx, &write).await?;
    Ok(Whole::json(&json!({ "path": path, "replaced": replaced })))
}
