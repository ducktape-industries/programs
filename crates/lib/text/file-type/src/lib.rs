//! The media type a file goes out with, told by its name.

pub fn content_type(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map(|(_, extension)| extension.to_ascii_lowercase());
    match extension.as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        Some("svg") => "image/svg+xml",
        Some("wav") => "audio/wav",
        Some("mp3") => "audio/mpeg",
        Some("ogg" | "oga") => "audio/ogg",
        Some("flac") => "audio/flac",
        Some("mov") => "video/quicktime",
        Some("mp4" | "m4v") => "video/mp4",
        Some("pdf") => "application/pdf",
        Some("txt" | "log") => "text/plain",
        Some("rs") => "text/x-rust",
        Some("py") => "text/x-python",
        Some("js" | "mjs") => "text/javascript",
        Some("ts" | "tsx") => "text/x-typescript",
        Some("go") => "text/x-go",
        Some("c" | "h") => "text/x-c",
        Some("cpp" | "cc" | "hpp") => "text/x-c++",
        Some("swift") => "text/x-swift",
        Some("kt") => "text/x-kotlin",
        Some("java") => "text/x-java",
        Some("sh" | "bash" | "zsh") => "text/x-shellscript",
        Some("toml") => "text/x-toml",
        Some("yaml" | "yml") => "text/yaml",
        Some("sql") => "text/x-sql",
        Some("diff" | "patch") => "text/x-diff",
        Some("css") => "text/css",
        Some("xml") => "text/xml",
        Some("md" | "markdown") => "text/markdown",
        Some("csv") => "text/csv",
        Some("json" | "schema") => "application/json",
        Some("html" | "htm") => "text/html",
        Some("zip") => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Whether a file of this name holds text to read, or nothing where its name does not say.
pub fn holds_text(name: &str) -> Option<bool> {
    match content_type(name) {
        "application/octet-stream" => None,
        media => Some(media.starts_with("text/") || media == "application/json"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_says_whether_there_is_text_to_read_or_nothing_of_it() {
        assert_eq!(holds_text("notice.md"), Some(true));
        assert_eq!(holds_text("prices.json"), Some(true));
        assert_eq!(holds_text("shop.png"), Some(false));
        assert_eq!(holds_text("Makefile"), None);
    }

    #[test]
    fn a_type_is_named_by_the_extension() {
        assert_eq!(content_type("A.PNG"), "image/png");
        assert_eq!(content_type("quack.WAV"), "audio/wav");
        assert_eq!(content_type("plan.svg"), "image/svg+xml");
        assert_eq!(content_type("notes.txt"), "text/plain");
        assert_eq!(content_type("Makefile"), "application/octet-stream");
        assert_eq!(content_type(".png"), "application/octet-stream");
    }
}
