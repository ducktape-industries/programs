//! The text a snippet shows: a file's first chunk read as text (`view::file_preview::text`), less a
//! character the chunk's end cut short, and of that its first lines.
pub(crate) const PREVIEW_LINES: usize = 6;

pub(crate) fn text(chunk: &[u8]) -> Option<String> {
    view::file_preview::text(chunk, false).map(str::to_owned)
}

pub(crate) fn lang(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(_, extension)| extension)
}

pub(crate) fn preview(text: &str) -> String {
    let lines: Vec<&str> = text.lines().take(PREVIEW_LINES).collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snippet_is_marked_up_by_its_extension() {
        assert_eq!(lang("src/lib.rs"), "rs");
        assert_eq!(lang("Makefile"), "");
    }

    #[test]
    fn a_chunk_reads_as_text_less_a_cut_character_and_binary_reads_as_none() {
        assert_eq!(text(b"ok\n").as_deref(), Some("ok\n"));
        let cut = &"aé".as_bytes()[..2];
        assert_eq!(text(cut).as_deref(), Some("a"));
        assert_eq!(text(&[b'a', 0xff, b'b']), None);
        let long: Vec<String> = (1..=9).map(|line| format!("line {line}")).collect();
        assert_eq!(preview(&long.join("\n")).lines().count(), PREVIEW_LINES);
    }
}
