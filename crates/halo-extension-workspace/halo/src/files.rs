//! `read`, `write` and `edit`: a file's text with line numbers as Claude Code's Read gives it, an
//! image as its own bytes, a PDF as its text page by page or one page drawn; a write or an edit
//! lands whole.
use abi::role::halo::{Contents, Ended};
use contract::{Edited, Written};
use program::Ctx;

use crate::answer::{Refused, Whole};
use crate::hosted::{self, Shell};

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

pub(crate) fn numbered(text: &str, offset: Option<u64>, limit: Option<u64>) -> String {
    let first = offset.unwrap_or(1).max(1);
    let skipped = usize::try_from(first - 1).unwrap_or(usize::MAX);
    let lines = text.lines().enumerate().skip(skipped);
    let limit = limit.map_or(usize::MAX, |limit| {
        usize::try_from(limit).unwrap_or(usize::MAX)
    });
    let taken = lines.take(limit);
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

async fn pdf(ctx: &Ctx, shell: &Shell, path: &str, page: Option<u32>) -> Result<Whole, Refused> {
    let Some(page) = page else {
        let text = ran(ctx, shell, "pdftotext", &["-layout", path, "-"]).await?;
        return Ok(Whole::text(pages_of(&String::from_utf8_lossy(&text))));
    };
    let number = page.to_string();
    let args = ["-png", "-singlefile", "-f", &number, "-l", &number, path];
    let drawn = ran(ctx, shell, "pdftoppm", &args).await?;
    Ok(Whole::bytes("image/png", drawn))
}

pub(crate) async fn read(
    ctx: &Ctx,
    shell: &Shell,
    path: String,
    offset: Option<u64>,
    limit: Option<u64>,
    pages: Option<u32>,
) -> Result<Whole, Refused> {
    let Contents { path, bytes } = read_file(ctx, shell, path).await?;
    if let Some(media) = image(&bytes) {
        return Ok(Whole::bytes(media, bytes));
    }
    if bytes.starts_with(b"%PDF-") {
        return pdf(ctx, shell, &path, pages).await;
    }
    if pages.is_some() {
        return Err(Refused::new(
            400,
            format!("pages reads a PDF, and {path} is none"),
        ));
    }
    let text = utf8(&path, bytes)?;
    Ok(Whole::text(numbered(&text, offset, limit)))
}

pub(crate) async fn write(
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

pub(crate) async fn edit(
    ctx: &Ctx,
    shell: &Shell,
    path: String,
    old: &str,
    new: &str,
    all: bool,
) -> Result<Whole, Refused> {
    let Contents { path, bytes } = read_file(ctx, shell, path).await?;
    let text = utf8(&path, bytes)?;
    let (text, replaced) = edited(&path, &text, old, new, all)?;
    let write = shell.write(path.clone(), text.into_bytes());
    let path: String = hosted::workdir(ctx, &write).await?;
    let replaced = replaced as u64;
    Ok(Whole::json(&Edited { path, replaced }))
}
