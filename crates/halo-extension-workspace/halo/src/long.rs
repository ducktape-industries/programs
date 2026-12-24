//! An answer longer than one call says: a part of it is answered, whole lines of its start or its
//! end, and all of it is kept as a file in the agent's own folder, where `read` goes on.
use contract::Long;
use program::Ctx;

use crate::answer::{Refused, Whole};
use crate::hosted::{self, Shell};

pub(crate) const PART: usize = 30_000;
const KEPT: &str = ".answers";

pub(crate) fn first_of(text: &str) -> &str {
    let part = &text[..text.floor_char_boundary(PART)];
    let whole_lines = part.rfind('\n').map_or(part.len(), |end| end + 1);
    &part[..whole_lines]
}

pub(crate) fn last_of(bytes: &[u8]) -> &[u8] {
    let part = &bytes[bytes.len().saturating_sub(PART)..];
    let line = part.iter().position(|byte| *byte == b'\n');
    let starts_a_character = |byte: &u8| byte & 0xc0 != 0x80;
    let whole_lines = match line {
        Some(end) if end + 1 < part.len() => end + 1,
        _ => part.iter().position(starts_a_character).unwrap_or(0),
    };
    &part[whole_lines..]
}

pub(crate) async fn kept(
    ctx: &Ctx,
    shell: &Shell,
    name: &str,
    bytes: Vec<u8>,
) -> Result<String, Refused> {
    let write = shell.write(format!("{KEPT}/{name}"), bytes);
    hosted::workdir(ctx, &write).await
}

pub(crate) fn goes_on(text: &str, kept: Result<String, Refused>) -> String {
    let first = first_of(text);
    let (shown, all) = (first.len(), text.len());
    let next = first.matches('\n').count() + 1;
    let ended = first.strip_suffix('\n').unwrap_or(first);
    let rest = match kept {
        Ok(at) => format!("all of it is at {at}, where read goes on from offset {next}"),
        Err(refused) => format!("the rest is in no file: {}", refused.error),
    };
    format!("{ended}\n[the first {shown} of {all} bytes: {rest}]\n")
}

pub(crate) async fn text(
    ctx: &Ctx,
    shell: &Shell,
    name: &str,
    text: String,
) -> Result<Whole, Refused> {
    if text.len() <= PART {
        return Ok(Whole::text(text));
    }
    let kept = kept(ctx, shell, name, text.clone().into_bytes()).await;
    Ok(Whole::text(goes_on(&text, kept)))
}

pub(crate) async fn output(
    ctx: &Ctx,
    shell: &Shell,
    name: &str,
    said: &mut Vec<u8>,
) -> Option<Long> {
    if said.len() <= PART {
        return None;
    }
    let bytes = said.len() as u64;
    let end = last_of(said).to_vec();
    let all = std::mem::replace(said, end);
    let kept = kept(ctx, shell, name, all).await;
    let (at, unkept) = match kept {
        Ok(at) => (Some(at), None),
        Err(refused) => (None, Some(refused.error)),
    };
    Some(Long { bytes, at, unkept })
}
