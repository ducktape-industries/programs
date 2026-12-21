//! Which preview a file gets in every view, decided here alone: a picture, a video, a sound, text,
//! a page, a json-render spec or a `.schema` record drawn, or a plain file row, told by its media type
//! (else its name) or its first bytes and by what the host draws; and the media type an upload is named with.
use crate::ImageFormat;
use crate::methods::Hosted;
use crate::picture::{format_of, picture_format};

// What the host draws beyond the pictures every host decodes, as `host.methods` tells it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shows {
    pub svg: bool,
}

impl Shows {
    pub fn of(hosted: Option<&Hosted>) -> Self {
        Shows {
            svg: hosted.is_some_and(Hosted::draws_svg_pictures),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preview {
    Picture,
    Video,
    Sound,
    Text,
    Page,
    /// a json-render spec, named with `SPEC_SUFFIX`, drawn as the screen it describes
    Spec,
    /// a borsh schema record, named with `SCHEMA_SUFFIX`, drawn as its shapes
    Schema,
    File,
}

const RASTERS: [&str; 5] = [
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/bmp",
];
const SVG: &str = "image/svg+xml";
pub const SPEC_SUFFIX: &str = ".spec.json";
pub const SCHEMA_SUFFIX: &str = ".schema";

// The media type a file named `name` is sent with, by its extension.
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
        Some("svg") => SVG,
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

// What a file sent as `content_type` and named `name` previews as where the host `shows` so much;
// a type that names nothing (none, or bare bytes) is read from the name.
pub fn of_type(content_type: &str, name: &str, shows: Shows) -> Preview {
    let essence = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let essence = match essence.as_str() {
        "" | "application/octet-stream" => self::content_type(name),
        typed => typed,
    };
    let lower = name.to_ascii_lowercase();
    let is_spec = lower.ends_with(SPEC_SUFFIX);
    let is_schema = lower.ends_with(SCHEMA_SUFFIX);
    match essence {
        typed if RASTERS.contains(&typed) => Preview::Picture,
        SVG if shows.svg => Preview::Picture,
        "text/html" => Preview::Page,
        "application/json" if is_spec => Preview::Spec,
        "application/json" if is_schema => Preview::Schema,
        "application/json" => Preview::Text,
        typed if typed.ends_with("+json") || typed.starts_with("text/") => Preview::Text,
        typed if typed.starts_with("video/") => Preview::Video,
        typed if typed.starts_with("audio/") => Preview::Sound,
        _ => Preview::File,
    }
}

// What a file named `name` holds by its name alone, as a listing names it without its bytes.
pub fn of_name(name: &str) -> Preview {
    of_type("", name, Shows { svg: true })
}

// Whether such a file is a picture some host draws, so its size and chunks are worth reading
// before the host says what it draws.
pub fn is_picture(content_type: &str, name: &str) -> bool {
    of_type(content_type, name, Shows { svg: true }) == Preview::Picture
}

// What a file named `name` previews as by its first `bytes`, where no media type came with it;
// `whole` when they are all of it.
pub fn of_bytes(name: &str, bytes: &[u8], whole: bool, shows: Shows) -> Preview {
    if drawn_format(bytes, shows).is_some() {
        return Preview::Picture;
    }
    match of_type("", name, shows) {
        Preview::Video => Preview::Video,
        _ if text(bytes, whole).is_none() => Preview::File,
        Preview::Page => Preview::Page,
        Preview::Spec => Preview::Spec,
        Preview::Schema => Preview::Schema,
        _ => Preview::Text,
    }
}

// The format the host draws a picture's first `bytes` as, where it draws them.
pub fn drawn_format(bytes: &[u8], shows: Shows) -> Option<ImageFormat> {
    format_of(bytes).filter(|format| *format != ImageFormat::Svg || shows.svg)
}

// The bytes as text: UTF-8, and a read cut inside a character's bytes still is, up to that
// character, unless `whole` says nothing was cut. A raster picture's bytes never are.
pub fn text(bytes: &[u8], whole: bool) -> Option<&str> {
    if picture_format(bytes).is_some() {
        return None;
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(cut) if cut.error_len().is_none() && !whole => {
            std::str::from_utf8(&bytes[..cut.valid_up_to()]).ok()
        }
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVG_BYTES: &[u8] = br#"<?xml version="1.0"?><svg viewBox="0 0 4 3"></svg>"#;

    fn shows(svg: bool) -> Shows {
        Shows { svg }
    }

    #[test]
    fn a_sent_type_previews_by_the_table() {
        let every = [
            ("image/png", Preview::Picture),
            ("IMAGE/JPEG; name=a", Preview::Picture),
            ("image/heic", Preview::File),
            ("video/mp4", Preview::Video),
            ("audio/wav", Preview::Sound),
            ("text/plain", Preview::Text),
            ("text/x-rust", Preview::Text),
            ("application/json", Preview::Text),
            ("application/ld+json", Preview::Text),
            ("text/html", Preview::Page),
            ("application/pdf", Preview::File),
        ];
        for (typed, preview) in every {
            assert_eq!(of_type(typed, "a", shows(true)), preview, "{typed}");
        }
        assert_eq!(of_type("", "clip.MOV", shows(false)), Preview::Video);
        assert_eq!(
            of_type("application/octet-stream", "index.htm", shows(false)),
            Preview::Page
        );
        assert_eq!(
            of_type("application/octet-stream", "Makefile", shows(false)),
            Preview::File
        );
    }

    #[test]
    fn an_svg_is_a_picture_only_where_the_host_draws_one() {
        assert_eq!(
            of_type("image/svg+xml", "a.svg", shows(true)),
            Preview::Picture
        );
        assert_eq!(
            of_type("image/svg+xml", "a.svg", shows(false)),
            Preview::File
        );
        assert_eq!(of_type("", "a.svg", shows(true)), Preview::Picture);
        assert!(is_picture("image/svg+xml", "a.svg"));
        assert!(!is_picture("image/tiff", "a.tiff"));
        assert_eq!(
            of_bytes("a.svg", SVG_BYTES, true, shows(true)),
            Preview::Picture
        );
        assert_eq!(
            of_bytes("a.svg", SVG_BYTES, true, shows(false)),
            Preview::Text
        );
        assert_eq!(drawn_format(SVG_BYTES, shows(true)), Some(ImageFormat::Svg));
        assert_eq!(drawn_format(SVG_BYTES, shows(false)), None);
        let hosted = |level| Hosted {
            level,
            kinds: Vec::new(),
        };
        assert_eq!(
            Shows::of(Some(&hosted(crate::wire::SVG_PICTURE_LEVEL))),
            shows(true)
        );
        assert_eq!(
            Shows::of(Some(&hosted(crate::wire::SVG_PICTURE_LEVEL - 1))),
            shows(false)
        );
        assert_eq!(Shows::of(None), shows(false));
    }

    #[test]
    fn bytes_with_no_type_preview_by_what_they_hold() {
        let png = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        assert_eq!(
            of_bytes("a.txt", &png, true, shows(false)),
            Preview::Picture
        );
        assert_eq!(
            of_bytes("clip.mp4", &[0, 1], true, shows(false)),
            Preview::Video
        );
        assert_eq!(
            of_bytes("index.html", b"<p>hi", true, shows(false)),
            Preview::Page
        );
        assert_eq!(
            of_bytes("README", b"plain", true, shows(false)),
            Preview::Text
        );
        assert_eq!(
            of_bytes("a.png", &[0xff, 0xfe], true, shows(false)),
            Preview::File
        );
        let cut = "caf\u{e9}".as_bytes();
        let cut = &cut[..cut.len() - 1];
        assert_eq!(text(cut, false), Some("caf"));
        assert_eq!(text(cut, true), None);
        assert_eq!(text(&png, false), None);
    }

    #[test]
    fn a_json_file_named_as_a_spec_is_a_spec() {
        assert_eq!(
            of_type("application/json", "form.spec.json", shows(false)),
            Preview::Spec
        );
        assert_eq!(of_type("", "Form.SPEC.JSON", shows(false)), Preview::Spec);
        assert_eq!(of_name("form.spec.json"), Preview::Spec);
        assert_eq!(of_name("data.json"), Preview::Text);
        assert_eq!(
            of_type("text/plain", "form.spec.json", shows(false)),
            Preview::Text
        );
        assert_eq!(
            of_bytes("form.spec.json", b"{}", true, shows(false)),
            Preview::Spec
        );
        assert_eq!(
            of_bytes("form.spec.json", &[0xff, 0xfe], true, shows(false)),
            Preview::File
        );
        assert_eq!(content_type("form.spec.json"), "application/json");
    }

    #[test]
    fn a_file_named_as_a_schema_is_a_schema() {
        assert_eq!(of_name("versions/001.schema"), Preview::Schema);
        assert_eq!(of_type("", "Chat.SCHEMA", shows(false)), Preview::Schema);
        assert_eq!(
            of_type("application/json", "chat.schema", shows(false)),
            Preview::Schema
        );
        assert_eq!(
            of_type("text/plain", "chat.schema", shows(false)),
            Preview::Text
        );
        assert_eq!(
            of_bytes("chat.schema", b"{}", true, shows(false)),
            Preview::Schema
        );
        assert_eq!(
            of_bytes("chat.schema", &[0xff, 0xfe], true, shows(false)),
            Preview::File
        );
        assert_eq!(content_type("chat.schema"), "application/json");
    }

    #[test]
    fn a_type_is_named_by_the_extension() {
        assert_eq!(content_type("A.PNG"), "image/png");
        assert_eq!(content_type("quack.WAV"), "audio/wav");
        assert_eq!(content_type("plan.svg"), "image/svg+xml");
        assert_eq!(content_type("notes.txt"), "text/plain");
        assert_eq!(content_type("Makefile"), "application/octet-stream");
        assert_eq!(content_type(".png"), "application/octet-stream");
        assert_eq!(of_name("plan.SVG"), Preview::Picture);
    }
}
