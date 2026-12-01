//! Which files a message carries draw as a snippet, and the text a snippet shows: the file's
//! first chunk read as UTF-8, less a character the chunk's end cut short.
use conversations::message::Attachment;

pub(crate) const PREVIEW_LINES: usize = 6;

pub(crate) fn is_snippet(file: &Attachment) -> bool {
    let kind = file.content_type.as_str();
    let page = kind == "text/html";
    let text = kind.starts_with("text/") && !page;
    let json = kind == "application/json" || kind.ends_with("+json");
    text || json
}

pub(crate) fn text(chunk: &[u8]) -> Option<String> {
    match std::str::from_utf8(chunk) {
        Ok(text) => Some(text.to_owned()),
        Err(cut) => {
            let cut_short = cut.error_len().is_none();
            cut_short.then(|| String::from_utf8_lossy(&chunk[..cut.valid_up_to()]).into_owned())
        }
    }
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

    fn file(name: &str, content_type: &str) -> Attachment {
        Attachment {
            path: format!("/home/a/{name}"),
            snapshot: [0; 32],
            name: name.into(),
            size: 1,
            content_type: content_type.into(),
        }
    }

    #[test]
    fn text_files_draw_as_snippets_and_pages_pictures_and_binaries_do_not() {
        assert!(is_snippet(&file("run.log", "text/plain")));
        assert!(is_snippet(&file("lib.rs", "text/x-rust")));
        assert!(is_snippet(&file("a.json", "application/json")));
        assert!(!is_snippet(&file("index.html", "text/html")));
        assert!(!is_snippet(&file("a.png", "image/png")));
        assert!(!is_snippet(&file("a.bin", "application/octet-stream")));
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
