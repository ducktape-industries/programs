//! Which preview a file gets in every view, decided here alone: a picture, a video, a sound, text,
//! a page, a json-render spec or a `.schema` record drawn, or a plain file row, told by its media type
//! (else its name) or its first bytes and by what the host draws.
pub use file_type::content_type;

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

// What a file sent as `content_type` and named `name` previews as where the host `shows` so much;
// a type that names nothing (none, or bare bytes) is read from the name.
pub fn of_type(content_type: &str, name: &str, shows: Shows) -> Preview {
    let essence = essence(content_type, name);
    let essence = essence.as_str();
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

fn essence(content_type: &str, name: &str) -> String {
    let typed = content_type.split(';').next().unwrap_or_default().trim();
    match typed.to_ascii_lowercase() {
        bare if matches!(bare.as_str(), "" | "application/octet-stream") => {
            file_type::content_type(name).to_owned()
        }
        typed => typed,
    }
}

// Whether such a file may be a picture that moves, which its type alone never says for sure.
pub fn may_move(content_type: &str, name: &str) -> bool {
    matches!(
        essence(content_type, name).as_str(),
        "image/gif" | "image/webp"
    )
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
    fn only_a_picture_of_a_type_that_holds_several_may_move() {
        assert!(may_move("image/gif", "a"));
        assert!(may_move("IMAGE/WEBP; q=1", "a"));
        assert!(may_move("application/octet-stream", "a.gif"));
        assert!(!may_move("image/png", "a.gif"));
        assert!(!may_move("video/mp4", "a.mp4"));
        assert!(!may_move("", "a.jpg"));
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
    fn a_name_alone_previews_by_its_extension() {
        assert_eq!(of_name("plan.SVG"), Preview::Picture);
    }
}
