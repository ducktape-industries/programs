//! Static metadata for a ducktape view. Parsing never instantiates or runs a view.

use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

use crate::methods::Capability;

pub const MANIFEST_SECTION: &str = "ducktape.view.manifest";
pub const NOTIFIER_MANIFEST_SECTION: &str = "ducktape.notify.manifest";

/// The manifest's lines, in order: what `export_view!` writes and
/// [`Manifest::parse`] reads, listed in `tests/golden/schema.txt` so a
/// line added or moved shows there like any other shape.
pub const LINES: [&str; 21] = [
    "ducktape.view.manifest",
    "name",
    "description",
    "capabilities",
    "min_width",
    "wire_id",
    "targets",
    "icon",
    "tint",
    "width",
    "hosts",
    "root",
    "group",
    "opens",
    "height",
    "order",
    "stills",
    "creates",
    "takes",
    "acts",
    "doorless",
];

/// Crosses the wire as `blob.manifest`'s answer, so its shape is in
/// `tests/golden/schema.txt` with the rest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Manifest {
    /// the wire the view was built against
    // since J-085 the [`crate::WIRE_LEVEL`] it was built at, in decimal
    // ([`Manifest::level`])
    pub wire_id: String,
    pub name: String,
    pub description: String,
    pub capabilities: Vec<Capability>,
    pub min_width: u32,
    // Line 7, read past and meaning nothing: a view addresses any
    // program. Views built before J-054 listed programs there; one
    // built since writes it empty.
    pub targets: Vec<String>,
    pub icon: String,
    pub tint: Tint,
    /// The width, in logical px, a desk window holding the view opens at;
    /// none for the app's own share of the desk.
    pub width: Option<u32>,
}

/// The colour a view asks its tile in, where the app lists it (a phone's
/// Home): a name from this closed set, never a value. The host owns what
/// each name looks like, in the light and in the dark, so a view picks a
/// meaning and every view's tile stays legible beside the others. `None`
/// is the neutral tile, and what a host reads for a tint it cannot name
/// ([`Manifest::parse`]).
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Tint {
    #[default]
    None,
    Blue,
    Teal,
    Green,
    Lime,
    Amber,
    Orange,
    Red,
    Pink,
    Violet,
}

impl Tint {
    pub const ALL: [Self; 10] = [
        Self::None,
        Self::Blue,
        Self::Teal,
        Self::Green,
        Self::Lime,
        Self::Amber,
        Self::Orange,
        Self::Red,
        Self::Pink,
        Self::Violet,
    ];

    /// The name a manifest spells it with.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Blue => "blue",
            Self::Teal => "teal",
            Self::Green => "green",
            Self::Lime => "lime",
            Self::Amber => "amber",
            Self::Orange => "orange",
            Self::Red => "red",
            Self::Pink => "pink",
            Self::Violet => "violet",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|known| known.as_str() == name)
    }
}

pub const fn is_host(host: &str) -> bool {
    let bytes = host.as_bytes();
    if bytes.is_empty() || bytes.len() > 253 {
        return false;
    }
    let (mut i, mut label, mut letters) = (0, 0, false);
    while i < bytes.len() {
        let byte = bytes[i];
        let end = i + 1 == bytes.len() || bytes[i + 1] == b'.';
        match byte {
            b'.' => label = 0,
            b'a'..=b'z' | b'0'..=b'9' | b'-' => {
                let first = label == 0;
                label += 1;
                if label > 63 || (byte == b'-' && (first || end)) {
                    return false;
                }
                letters |= byte.is_ascii_lowercase() || byte == b'-';
            }
            _ => return false,
        }
        if byte == b'.' && (i == 0 || end) {
            return false;
        }
        i += 1;
    }
    letters
}

pub fn hosts(text: &str) -> Vec<String> {
    let listed = text
        .split('\n')
        .nth(10)
        .and_then(comma_terminated_items)
        .unwrap_or_default();
    match listed.iter().all(|host| is_host(host)) {
        true => listed.into_iter().map(str::to_owned).collect(),
        false => Vec::new(),
    }
}

pub fn sizes_root(text: &str) -> Option<u32> {
    text.split('\n').nth(11).and_then(canonical_positive)
}

pub fn group(text: &str) -> Option<String> {
    let named = text.split('\n').nth(12).filter(|group| !group.is_empty());
    named.filter(|group| is_group(group)).map(str::to_owned)
}

pub const fn is_group(group: &str) -> bool {
    !has_control(group)
}

pub fn opens(text: &str) -> Vec<String> {
    let listed = text
        .split('\n')
        .nth(13)
        .and_then(comma_terminated_items)
        .unwrap_or_default();
    match listed.iter().all(|extension| is_extension(extension)) {
        true => listed.into_iter().map(str::to_owned).collect(),
        false => Vec::new(),
    }
}

pub fn height(text: &str) -> Option<u32> {
    text.split('\n').nth(14).and_then(canonical_positive)
}

pub fn order(text: &str) -> Option<u32> {
    text.split('\n').nth(15).and_then(canonical_positive)
}

pub fn stills(text: &str) -> bool {
    text.split('\n').nth(16) == Some("1")
}

pub fn doorless(text: &str) -> bool {
    text.split('\n').nth(20) == Some("1")
}

pub fn creates(text: &str) -> Vec<String> {
    let listed = text
        .split('\n')
        .nth(17)
        .and_then(comma_terminated_items)
        .unwrap_or_default();
    match listed.iter().all(|label| is_creates_label(label)) {
        true => listed.into_iter().map(str::to_owned).collect(),
        false => Vec::new(),
    }
}

pub const fn is_creates_label(label: &str) -> bool {
    let bytes = label.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b',' {
            return false;
        }
        i += 1;
    }
    !bytes.is_empty() && !has_control(label)
}

pub fn acts(text: &str) -> Vec<String> {
    let listed = text
        .split('\n')
        .nth(19)
        .and_then(comma_terminated_items)
        .unwrap_or_default();
    match listed.iter().all(|label| is_creates_label(label)) {
        true => listed.into_iter().map(str::to_owned).collect(),
        false => Vec::new(),
    }
}

pub fn takes(text: &str) -> Vec<String> {
    let listed = text
        .split('\n')
        .nth(18)
        .and_then(comma_terminated_items)
        .unwrap_or_default();
    match listed.iter().all(|taken| is_taken_type(taken)) {
        true => listed.into_iter().map(str::to_owned).collect(),
        false => Vec::new(),
    }
}

pub fn taken_type(program: &str, kind: &str) -> String {
    format!("{program}/{kind}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken {
    pub id: String,
    pub anchor: Vec<(String, String)>,
    pub seq: Option<u64>,
}

impl Taken {
    pub fn route(&self) -> String {
        let mut segments = vec![self.id.clone()];
        segments.extend(self.anchor.iter().map(|(kind, id)| format!("{kind}:{id}")));
        segments.extend(self.seq.map(|seq| seq.to_string()));
        segments.join("/")
    }

    pub fn of_route(route: &str) -> Option<Self> {
        let mut segments = route.split('/');
        let id = segments.next().filter(|id| !id.is_empty())?.to_owned();
        let rest: Vec<&str> = segments.collect();
        let (parts, seq) = match rest.split_last() {
            Some((last, parts)) if !last.contains(':') => (parts, Some(last.parse().ok()?)),
            _ => (&rest[..], None),
        };
        let anchor = parts
            .iter()
            .map(|part| {
                let (kind, id) = part.split_once(':')?;
                (!kind.is_empty() && !id.is_empty()).then(|| (kind.to_owned(), id.to_owned()))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self { id, anchor, seq })
    }

    pub fn marked_route(&self, kind: &str) -> String {
        format!("{kind}:{}", self.route())
    }

    pub fn route_for(&self, kind: &str, level: u32) -> String {
        match level >= crate::MARKED_TAKEN_LEVEL {
            true => self.marked_route(kind),
            false => self.route(),
        }
    }

    pub fn of_marked(route: &str, kind: &str) -> Option<Self> {
        Self::of_route(route.strip_prefix(kind)?.strip_prefix(':')?)
    }

    pub fn of_taken(route: &str, kind: &str) -> Option<Self> {
        Self::of_marked(route, kind).or_else(|| Self::of_route(route))
    }
}

pub const fn is_taken_type(taken: &str) -> bool {
    let bytes = taken.as_bytes();
    if bytes.is_empty() || bytes[0] == b'/' || bytes[bytes.len() - 1] == b'/' || has_control(taken)
    {
        return false;
    }
    let mut slashes = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b',' | b' ' => return false,
            b'/' if bytes[i - 1] == b'/' => return false,
            b'/' => slashes += 1,
            _ => {}
        }
        i += 1;
    }
    slashes >= 1
}

pub const fn is_extension(extension: &str) -> bool {
    let bytes = extension.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !matches!(bytes[i], b'a'..=b'z' | b'0'..=b'9') {
            return false;
        }
        i += 1;
    }
    !bytes.is_empty()
}

pub const fn is_icon(icon: &str) -> bool {
    icon.is_empty() || (crate::safe_asset_path(icon) && !has_control(icon))
}

const fn has_control(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c1 = bytes[i] == 0xc2 && i + 1 < bytes.len() && matches!(bytes[i + 1], 0x80..=0x9f);
        if bytes[i] < 0x20 || bytes[i] == 0x7f || c1 {
            return true;
        }
        i += 1;
    }
    false
}

/// Extracts exactly one current manifest from a view's core module.
/// Returns `None` for missing, duplicate, malformed, or out-of-bounds metadata.
/// This parses the binary structure; it does not validate the exports or execute it.
#[cfg(feature = "manifest")]
pub fn read_manifest(bytes: &[u8]) -> Option<Manifest> {
    read_manifest_noting(bytes).map(|(manifest, _)| manifest)
}

// [`read_manifest`], and the capabilities it left out
// ([`Manifest::parse_noting`]).
#[cfg(feature = "manifest")]
pub fn read_manifest_noting(bytes: &[u8]) -> Option<(Manifest, Vec<String>)> {
    Manifest::parse_noting(manifest_section_text(bytes)?)
}

#[cfg(feature = "manifest")]
pub fn read_hosts(bytes: &[u8]) -> Vec<String> {
    manifest_section_text(bytes).map(hosts).unwrap_or_default()
}

#[cfg(feature = "manifest")]
pub fn read_sizes_root(bytes: &[u8]) -> Option<u32> {
    manifest_section_text(bytes).and_then(sizes_root)
}

#[cfg(feature = "manifest")]
pub fn read_group(bytes: &[u8]) -> Option<String> {
    manifest_section_text(bytes).and_then(group)
}

#[cfg(feature = "manifest")]
pub fn read_opens(bytes: &[u8]) -> Vec<String> {
    manifest_section_text(bytes).map(opens).unwrap_or_default()
}

#[cfg(feature = "manifest")]
pub fn read_height(bytes: &[u8]) -> Option<u32> {
    manifest_section_text(bytes).and_then(height)
}

#[cfg(feature = "manifest")]
pub fn read_order(bytes: &[u8]) -> Option<u32> {
    manifest_section_text(bytes).and_then(order)
}

#[cfg(feature = "manifest")]
pub fn read_notifier_manifest(bytes: &[u8]) -> Option<Manifest> {
    Manifest::parse(section_text(bytes, NOTIFIER_MANIFEST_SECTION)?)
}

#[cfg(feature = "manifest")]
pub fn read_notifier_hosts(bytes: &[u8]) -> Vec<String> {
    section_text(bytes, NOTIFIER_MANIFEST_SECTION)
        .map(hosts)
        .unwrap_or_default()
}

#[cfg(feature = "manifest")]
pub fn read_stills(bytes: &[u8]) -> bool {
    manifest_section_text(bytes).is_some_and(stills)
}

#[cfg(feature = "manifest")]
pub fn read_creates(bytes: &[u8]) -> Vec<String> {
    manifest_section_text(bytes)
        .map(creates)
        .unwrap_or_default()
}

#[cfg(feature = "manifest")]
pub fn read_takes(bytes: &[u8]) -> Vec<String> {
    manifest_section_text(bytes).map(takes).unwrap_or_default()
}

#[cfg(feature = "manifest")]
pub fn read_acts(bytes: &[u8]) -> Vec<String> {
    manifest_section_text(bytes).map(acts).unwrap_or_default()
}

#[cfg(feature = "manifest")]
pub fn read_doorless(bytes: &[u8]) -> bool {
    manifest_section_text(bytes).is_some_and(doorless)
}

#[cfg(feature = "manifest")]
fn manifest_section_text(bytes: &[u8]) -> Option<&str> {
    section_text(bytes, MANIFEST_SECTION)
}

#[cfg(feature = "manifest")]
fn section_text<'a>(bytes: &'a [u8], name: &str) -> Option<&'a str> {
    let mut payloads = wasmparser::Parser::new(0).parse_all(bytes);
    let Some(Ok(wasmparser::Payload::Version {
        encoding: wasmparser::Encoding::Module,
        ..
    })) = payloads.next()
    else {
        return None;
    };
    let mut manifest = None;
    for payload in payloads {
        if let wasmparser::Payload::CustomSection(section) = payload.ok()?
            && section.name() == name
        {
            if manifest.is_some() {
                return None;
            }
            manifest = Some(std::str::from_utf8(section.data()).ok()?);
        }
    }
    manifest
}

impl Manifest {
    // Parses the ten-line ([`LINES`]) `ducktape.view.manifest` text and
    // its bounds; an icon that is not an asset path ([`is_icon`]) refuses
    // it. Line 7 is read as a list and given no meaning. Since J-085 a
    // line past the ones this host knows is read past, and a capability
    // it does not know is left out: it grants nothing on a host that has
    // no such capability, and [`Manifest::parse_noting`] says which were
    // left out, for the host to log.
    //
    // The tint and the width alone are read leniently: a tint this host
    // does not know, a width that is not one in canonical decimal, or no
    // ninth or tenth line at all (a view built before them), reads as
    // [`Tint::None`], the neutral tile, and as no width, the app's own
    // share. A look grants nothing, so reading it as none narrows
    // nothing, and a view built against another wire still runs (a host
    // refuses a manifest, never a look).
    pub fn parse(text: &str) -> Option<Self> {
        Self::parse_noting(text).map(|(manifest, _)| manifest)
    }

    // [`Manifest::parse`], and the capabilities line 4 names that this
    // host does not know, which the manifest leaves out.
    pub fn parse_noting(text: &str) -> Option<(Self, Vec<String>)> {
        if text.chars().any(|c| c.is_control() && c != '\n') {
            return None;
        }
        let mut lines = text.split('\n');
        if lines.next()? != "ducktape.view.manifest" {
            return None;
        }
        let name = lines.next()?.to_owned();
        let description = lines.next()?.to_owned();
        let mut unknown = Vec::new();
        let mut capabilities = Vec::new();
        for name in comma_terminated_items(lines.next()?)? {
            match Capability::parse(name) {
                Some(known) => capabilities.push(known),
                None if name.is_empty() => return None,
                None => unknown.push(name.to_owned()),
            }
        }
        let min_width = canonical_positive(lines.next()?)?;
        let wire_id = lines.next()?.to_owned();
        let targets: Vec<String> = comma_terminated_items(lines.next()?)?
            .into_iter()
            .map(str::to_owned)
            .collect();
        let icon = lines.next()?.to_owned();
        let tint = lines.next().and_then(Tint::parse).unwrap_or_default();
        let width = lines.next().and_then(canonical_positive);
        let manifest = Self {
            wire_id,
            name,
            description,
            capabilities,
            min_width,
            targets,
            icon,
            tint,
            width,
        };
        manifest.within_bounds().then_some((manifest, unknown))
    }

    // The wire level the view was built at ([`crate::WIRE_LEVEL`]): line 6
    // in canonical decimal. A view built before J-085 wrote its `WIRE_ID`
    // there, sixteen hex digits, which is level 0.
    pub fn level(&self) -> u32 {
        self.wire_id
            .parse::<u32>()
            .ok()
            .filter(|level| level.to_string() == self.wire_id)
            .unwrap_or(0)
    }

    fn within_bounds(&self) -> bool {
        !self.name.is_empty()
            && !self.wire_id.is_empty()
            && self
                .wire_id
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
            && is_icon(&self.icon)
    }
}

fn canonical_positive(line: &str) -> Option<u32> {
    line.parse::<u32>()
        .ok()
        .filter(|n| n.to_string() == line && *n >= 1)
}

fn comma_terminated_items(line: &str) -> Option<Vec<&str>> {
    match line.is_empty() {
        true => Some(Vec::new()),
        false => Some(line.strip_suffix(',')?.split(',').collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "manifest")]
    #[test]
    fn extraction_rejects_duplicate_and_truncated_sections() {
        let mut bytes = b"\0asm\x01\0\0\0".to_vec();
        let text = b"ducktape.view.manifest\nSized\n\n\n640\n0123abcd\n\n\nnone\n";
        let mut section = vec![
            0,
            (1 + MANIFEST_SECTION.len() + text.len()) as u8,
            MANIFEST_SECTION.len() as u8,
        ];
        section.extend_from_slice(MANIFEST_SECTION.as_bytes());
        section.extend_from_slice(text);
        bytes.extend_from_slice(&section);
        assert_eq!(read_manifest(&bytes).unwrap().min_width, 640);
        let mut duplicate = bytes.clone();
        duplicate.extend_from_slice(&section);
        assert!(
            read_manifest(&duplicate).is_none(),
            "duplicate manifest accepted"
        );
        bytes.extend_from_slice(&[0, 127]);
        assert!(
            read_manifest(&bytes).is_none(),
            "truncated section accepted"
        );
        assert!(
            read_manifest(b"\0asm\x0d\0\x01\0").is_none(),
            "component accepted"
        );
    }

    #[cfg(feature = "manifest")]
    #[test]
    fn a_view_module_carries_its_notifiers_manifest_in_a_section_of_its_own() {
        let custom = |name: &str, text: &[u8]| {
            let mut section = vec![0, (1 + name.len() + text.len()) as u8, name.len() as u8];
            section.extend_from_slice(name.as_bytes());
            section.extend_from_slice(text);
            section
        };
        let view = b"ducktape.view.manifest\nSized\n\n\n640\n0123abcd\n\n\nnone\n";
        let notifier = b"ducktape.view.manifest\nNotices\n\n\n640\n0123abcd\n\n\nnone\n";
        let mut bytes = b"\0asm\x01\0\0\0".to_vec();
        bytes.extend_from_slice(&custom(MANIFEST_SECTION, view));
        assert!(read_notifier_manifest(&bytes).is_none());
        bytes.extend_from_slice(&custom(NOTIFIER_MANIFEST_SECTION, notifier));
        assert_eq!(read_manifest(&bytes).unwrap().name, "Sized");
        assert_eq!(read_notifier_manifest(&bytes).unwrap().name, "Notices");
        let alone = [
            &b"\0asm\x01\0\0\0"[..],
            &custom(NOTIFIER_MANIFEST_SECTION, notifier),
        ]
        .concat();
        assert!(read_manifest(&alone).is_none());
    }

    #[test]
    fn the_manifest_format_is_strict() {
        let good =
            "ducktape.view.manifest\nSized\nDescription\nclock,store,\n480\n0123abcd\n\n\nnone\n";
        let parsed = Manifest::parse(good).unwrap();
        assert_eq!(parsed.capabilities, [Capability::Clock, Capability::Store]);
        assert_eq!(
            (&*parsed.name, &*parsed.description),
            ("Sized", "Description")
        );
        assert!(parsed.targets.is_empty());
        assert!(parsed.icon.is_empty());
        assert_eq!(parsed.tint, Tint::None);
        assert_eq!(parsed.width, None);
        for invalid in [
            "Sized\nDescription\nclock,",
            "ducktape.view\nSized\nDescription\nclock,\n480\n0123abcd\n\n\nnone\n",
            "ducktape.view.manifest\nSized\nDescription\n\n480",
            "ducktape.view.manifest\nSized\nDescription\n\n480\n0123abcd",
            "ducktape.view.manifest\nSized\nDescription\n\n480\n0123abcd\n",
            "ducktape.view.manifest\nSized\nDescription\nclock\n480\n0123abcd\n\n\nnone\n",
            "ducktape.view.manifest\nSized\nDescription\nclock,,\n480\n0123abcd\n\n\nnone\n",
        ] {
            assert!(
                Manifest::parse(invalid).is_none(),
                "accepted malformed manifest: {invalid}"
            );
        }
    }

    #[test]
    fn a_manifest_carries_its_min_width() {
        let parse = |width: &str| {
            Manifest::parse(&format!(
                "ducktape.view.manifest\nApp\n\n\n{width}\n0123abcd\n\n\nnone\n"
            ))
        };
        assert_eq!(parse("480").unwrap().min_width, 480);
        assert_eq!(parse("1").unwrap().min_width, 1);
        assert_eq!(parse("8192").unwrap().min_width, 8192);
        for invalid in [
            "",
            "0",
            "01",
            "+480",
            "-1",
            "480.0",
            " 480",
            "4294967296",
            "none",
            "1180,760",
        ] {
            assert!(parse(invalid).is_none(), "accepted {invalid:?}");
        }
        assert!(
            Manifest::parse("ducktape.view.manifest\nApp\n\n\n480\n480\n\n\nnone\n\n").is_some(),
            "an eleventh line refused"
        );
    }

    #[test]
    fn line_seven_is_read_and_grants_nothing() {
        let parse = |caps: &str, targets: &str| {
            Manifest::parse(&format!(
                "ducktape.view.manifest\nApp\n\n{caps}\n480\n0123abcd\n{targets}\n\nnone\n"
            ))
        };
        assert_eq!(
            parse("op,program,", "chat,identity,").unwrap().targets,
            ["chat", "identity"]
        );
        for caps in ["op,", "program,", "op,program,", ""] {
            assert!(parse(caps, "").unwrap().targets.is_empty(), "{caps:?}");
        }
        assert!(
            parse("op,", "a/b,").is_some(),
            "line 7 names nothing to check"
        );
        assert!(parse("op,", "chat").is_none(), "a list ends in a comma");
    }

    #[test]
    fn a_manifest_carries_its_icon() {
        let parse = |icon: &str| {
            Manifest::parse(&format!(
                "ducktape.view.manifest\nApp\n\n\n480\n0123abcd\n\n{icon}\nnone\n"
            ))
        };
        assert_eq!(parse("icons/hammer.svg").unwrap().icon, "icons/hammer.svg");
        assert_eq!(parse("").unwrap().icon, "");
        let long = format!("icons/{}", "x".repeat(1000));
        assert_eq!(parse(&long).unwrap().icon, long);
        for invalid in ["/abs", "a/../b", "a/./b", "..", "a//b", "a/", "a\\b", "c:x"] {
            assert!(parse(invalid).is_none(), "accepted {invalid:?}");
        }
        for control in ["a\nb", "a\tb", "a\u{7f}b", "a\u{85}b"] {
            assert!(!is_icon(control), "accepted {control:?}");
        }
        assert!(is_icon("icons/\u{e9}.svg"));
    }

    #[test]
    fn a_manifest_carries_its_tint() {
        let parse = |tint: &str| {
            Manifest::parse(&format!(
                "ducktape.view.manifest\nApp\n\n\n480\n0123abcd\n\n\n{tint}\n"
            ))
        };
        for tint in Tint::ALL {
            assert_eq!(parse(tint.as_str()).unwrap().tint, tint);
        }
        for unknown in ["", "Blue", " blue", "blue,", "#2a6", "grey", "indigo"] {
            assert_eq!(parse(unknown).unwrap().tint, Tint::None, "{unknown:?}");
        }
        let before =
            Manifest::parse("ducktape.view.manifest\nApp\n\nclock,\n480\n0123abcd\n\nicons/a.svg")
                .expect("an eight-line manifest reads");
        assert_eq!(
            (before.tint, &*before.icon, &*before.capabilities),
            (Tint::None, "icons/a.svg", &[Capability::Clock][..])
        );
    }

    #[test]
    fn a_manifest_carries_its_width() {
        let parse = |width: &str| {
            Manifest::parse(&format!(
                "ducktape.view.manifest\nApp\n\n\n480\n0123abcd\n\n\nblue\n{width}"
            ))
        };
        assert_eq!(parse("1200").unwrap().width, Some(1200));
        assert_eq!(parse("1").unwrap().width, Some(1));
        assert_eq!(parse("").unwrap().width, None);
        for unreadable in [
            "0",
            "01",
            "+1200",
            "-1",
            "1200.0",
            " 1200",
            "4294967296",
            "none",
            "1200,800",
        ] {
            let manifest = parse(unreadable).unwrap();
            assert_eq!(
                (manifest.width, manifest.tint),
                (None, Tint::Blue),
                "{unreadable:?}"
            );
        }
        let before = Manifest::parse(
            "ducktape.view.manifest\nApp\n\nclock,\n480\n0123abcd\n\nicons/a.svg\nblue",
        )
        .expect("a nine-line manifest reads");
        assert_eq!(
            (before.width, before.tint, &*before.icon),
            (None, Tint::Blue, "icons/a.svg")
        );
    }

    #[test]
    fn a_later_builds_manifest_reads() {
        let text = "ducktape.view.manifest\nApp\n\nclock,teleport,store,\n480\n7\n\n\nblue\n900\nan eleventh line\n";
        let (manifest, unknown) = Manifest::parse_noting(text).unwrap();
        assert_eq!(
            manifest.capabilities,
            [Capability::Clock, Capability::Store]
        );
        assert_eq!(unknown, ["teleport"]);
        assert_eq!((manifest.width, manifest.tint), (Some(900), Tint::Blue));
        assert_eq!(manifest.level(), 7);
        let level = |id: &str| {
            Manifest::parse(&format!(
                "ducktape.view.manifest\nApp\n\n\n480\n{id}\n\n\nnone\n"
            ))
            .unwrap()
            .level()
        };
        assert_eq!(level("1"), 1);
        assert_eq!(level(&crate::WIRE_LEVEL.to_string()), crate::WIRE_LEVEL);
        for before in ["cd5911c62028048f", "ce6c54ef404b8852", "01", "0123abcd"] {
            assert_eq!(level(before), 0, "{before}");
        }
    }

    #[test]
    fn a_manifest_says_the_root_its_window_sizes_were_written_at() {
        let base = "ducktape.view.manifest\nApp\n\n\n480\n10\n\n\nnone\n1200\n";
        assert_eq!(sizes_root(&format!("{base}\n16")), Some(16));
        assert_eq!(
            sizes_root(&format!("{base}venus.web.telegram.org,\n16")),
            Some(16)
        );
        assert_eq!(sizes_root(base), None);
        assert_eq!(sizes_root(&format!("{base}venus.web.telegram.org,")), None);
        for unreadable in ["0", "16.0", "016", "-16", " 16"] {
            assert_eq!(
                sizes_root(&format!("{base}\n{unreadable}")),
                None,
                "{unreadable}"
            );
        }
        let manifest = Manifest::parse(&format!("{base}\n16")).unwrap();
        assert_eq!((manifest.min_width, manifest.width), (480, Some(1200)));
    }

    #[test]
    fn a_manifest_names_its_group_and_one_built_before_it_names_none() {
        let base = "ducktape.view.manifest\nApp\n\n\n480\n20\n\n\nnone\n\n\n13";
        assert_eq!(
            group(&format!("{base}\nMonitor")).as_deref(),
            Some("Monitor")
        );
        assert_eq!(group(&format!("{base}\n")), None);
        assert_eq!(group(base), None);
        assert_eq!(
            group(&format!("{base}\nMonitor\nlater")).as_deref(),
            Some("Monitor")
        );
        assert_eq!(group(&format!("{base}\nMon\u{7}itor")), None);
        assert!(Manifest::parse(&format!("{base}\nMonitor")).is_some());
        assert!(!is_group("two\nlines"));
    }

    #[test]
    fn a_manifest_says_its_window_height_and_one_built_before_it_says_none() {
        let base = "ducktape.view.manifest\nApp\n\n\n320\n33\n\n\nnone\n420\n\n13\n\n";
        assert_eq!(height(&format!("{base}\n780")), Some(780));
        assert_eq!(height(&format!("{base}grida,\n780")), Some(780));
        assert_eq!(height(&format!("{base}\n")), None);
        assert_eq!(height(base), None);
        for unreadable in ["0", "780.0", "0780", "-780", " 780"] {
            assert_eq!(
                height(&format!("{base}\n{unreadable}")),
                None,
                "{unreadable}"
            );
        }
        let manifest = Manifest::parse(&format!("{base}\n780")).unwrap();
        assert_eq!((manifest.min_width, manifest.width), (320, Some(420)));
    }

    #[test]
    fn a_manifest_says_whether_its_view_draws_stills_and_one_built_before_it_says_not() {
        let base = "ducktape.view.manifest\nApp\n\n\n320\n34\n\n\nnone\n420\n\n13\n\n\n780\n2";
        assert!(stills(&format!("{base}\n1")));
        assert!(stills(&format!("{base}\n1\nlater")));
        assert!(!stills(&format!("{base}\n")));
        assert!(!stills(base));
        for unreadable in ["0", "true", "01", " 1"] {
            assert!(!stills(&format!("{base}\n{unreadable}")), "{unreadable}");
        }
        assert_eq!(order(&format!("{base}\n1")), Some(2));
    }

    #[test]
    fn a_manifest_says_whether_its_view_has_no_door_and_one_built_before_it_has_one() {
        let base =
            "ducktape.view.manifest\nApp\n\n\n320\n90\n\n\nnone\n420\n\n13\n\n\n780\n2\n\n\n\n";
        assert!(doorless(&format!("{base}\n1")));
        assert!(doorless(&format!("{base}\n1\nlater")));
        assert!(!doorless(&format!("{base}\n")));
        assert!(!doorless(base));
        for unreadable in ["0", "true", "01", " 1"] {
            assert!(!doorless(&format!("{base}\n{unreadable}")), "{unreadable}");
        }
        assert!(!stills(&format!("{base}\n1")));
        assert_eq!(order(&format!("{base}\n1")), Some(2));
        assert!(Manifest::parse(&format!("{base}\n1")).is_some());
    }

    #[test]
    fn a_manifest_lists_what_its_view_creates_and_one_built_before_it_lists_none() {
        let base = "ducktape.view.manifest\nApp\n\n\n320\n56\n\n\nnone\n420\n\n13\n\n\n780\n2\n";
        assert_eq!(creates(&format!("{base}\nChat,Page,")), ["Chat", "Page"]);
        assert_eq!(creates(&format!("{base}\nChat,\nlater")), ["Chat"]);
        assert!(creates(&format!("{base}\n")).is_empty());
        assert!(creates(base).is_empty());
        for unreadable in ["Chat", ",", "Chat,,", "Ch\u{7}at,"] {
            assert!(
                creates(&format!("{base}\n{unreadable}")).is_empty(),
                "{unreadable}"
            );
        }
        assert!(stills(&format!("{base}1\nChat,")));
        assert!(Manifest::parse(&format!("{base}\nChat,")).is_some());
    }

    #[test]
    fn a_manifest_lists_the_resource_types_its_view_takes_and_one_built_before_it_lists_none() {
        let base =
            "ducktape.view.manifest\nApp\n\n\n320\n59\n\n\nnone\n420\n\n13\n\n\n780\n2\n\nChat,";
        assert_eq!(
            takes(&format!(
                "{base}\nchat/room,ducktape-industries/pages/page,"
            )),
            ["chat/room", "ducktape-industries/pages/page"]
        );
        assert_eq!(takes(&format!("{base}\nchat/room,\nlater")), ["chat/room"]);
        assert!(takes(&format!("{base}\n")).is_empty());
        assert!(takes(base).is_empty());
        for unreadable in [
            "chat/room",
            ",",
            "chat,",
            "/room,",
            "chat/,",
            "chat//room,",
            "chat/ room,",
            "chat/ro\u{7}om,",
            "chat/room,,",
        ] {
            assert!(
                takes(&format!("{base}\n{unreadable}")).is_empty(),
                "{unreadable}"
            );
        }
        assert_eq!(
            takes(&format!("{base}\n{},", taken_type("chat", "room"))),
            ["chat/room"]
        );
        assert_eq!(creates(&format!("{base}\nchat/room,")), ["Chat"]);
        assert!(Manifest::parse(&format!("{base}\nchat/room,")).is_some());
    }

    #[test]
    fn a_manifest_lists_the_actions_its_view_takes_and_one_built_before_it_lists_none() {
        let base = "ducktape.view.manifest\nApp\n\n\n320\n76\n\n\nnone\n420\n\n13\n\n\n780\n2\n\nChat,\nchat/room,";
        assert_eq!(
            acts(&format!("{base}\nrename,delete,")),
            ["rename", "delete"]
        );
        assert_eq!(acts(&format!("{base}\nrename,\nlater")), ["rename"]);
        assert!(acts(&format!("{base}\n")).is_empty());
        assert!(acts(base).is_empty());
        for unreadable in ["rename", ",", "rename,,", "ren\u{7}ame,"] {
            assert!(
                acts(&format!("{base}\n{unreadable}")).is_empty(),
                "{unreadable}"
            );
        }
        assert_eq!(takes(&format!("{base}\nrename,")), ["chat/room"]);
        assert_eq!(creates(&format!("{base}\nrename,")), ["Chat"]);
        assert!(Manifest::parse(&format!("{base}\nrename,")).is_some());
    }

    #[test]
    fn a_taken_route_names_the_resource_then_its_anchor_then_the_message() {
        let threaded = Taken {
            id: "channel-1".into(),
            anchor: vec![("thread".into(), "7".into())],
            seq: Some(9),
        };
        assert_eq!(threaded.route(), "channel-1/thread:7/9");
        assert_eq!(Taken::of_route("channel-1/thread:7/9"), Some(threaded));
        let room = Taken {
            id: "channel-1".into(),
            anchor: vec![],
            seq: None,
        };
        assert_eq!(room.route(), "channel-1");
        assert_eq!(Taken::of_route("channel-1"), Some(room));
        assert_eq!(
            Taken::of_route("12/12"),
            Some(Taken {
                id: "12".into(),
                anchor: vec![],
                seq: Some(12),
            })
        );
        for unreadable in [
            "",
            "/9",
            "channel-1/x",
            "channel-1/:7",
            "channel-1/thread:/9",
            "channel-1/9/thread:7",
        ] {
            assert_eq!(Taken::of_route(unreadable), None, "{unreadable}");
        }
    }

    #[test]
    fn a_marked_route_names_its_kind_first_and_reads_back_only_for_that_kind() {
        let threaded = Taken {
            id: "channel-1".into(),
            anchor: vec![("thread".into(), "7".into())],
            seq: Some(9),
        };
        let marked = "room:channel-1/thread:7/9";
        assert_eq!(threaded.marked_route("room"), marked);
        assert_eq!(
            threaded.route_for("room", crate::MARKED_TAKEN_LEVEL),
            marked
        );
        let older = crate::MARKED_TAKEN_LEVEL - 1;
        assert_eq!(threaded.route_for("room", older), "channel-1/thread:7/9");
        assert_eq!(Taken::of_marked(marked, "room"), Some(threaded.clone()));
        assert_eq!(Taken::of_taken(marked, "room"), Some(threaded.clone()));
        let plain = "channel-1/thread:7/9";
        assert_eq!(Taken::of_taken(plain, "room"), Some(threaded));
        for unmarked in [plain, "page:12/9", "room/12", "roomy:12", "room:"] {
            assert_eq!(Taken::of_marked(unmarked, "room"), None, "{unmarked}");
        }
        assert_eq!(Taken::of_marked("1421000001/61", "page"), None);
    }

    #[test]
    fn a_manifest_says_its_order_and_one_built_before_it_says_none() {
        let base = "ducktape.view.manifest\nApp\n\n\n320\n34\n\n\nnone\n420\n\n13\n\n\n780";
        assert_eq!(order(&format!("{base}\n2")), Some(2));
        assert_eq!(order(&format!("{base}\n")), None);
        assert_eq!(order(base), None);
        assert_eq!(order(&format!("{base}\n2\nlater")), Some(2));
        for unreadable in ["0", "2.0", "02", "-2", " 2"] {
            assert_eq!(
                order(&format!("{base}\n{unreadable}")),
                None,
                "{unreadable}"
            );
        }
        let manifest = Manifest::parse(&format!("{base}\n2")).unwrap();
        assert_eq!(height(&format!("{base}\n2")), Some(780));
        assert_eq!((manifest.min_width, manifest.width), (320, Some(420)));
    }

    #[test]
    fn a_manifest_lists_its_hosts_and_an_unreadable_line_lists_none() {
        let text = |hosts: &str| {
            format!("ducktape.view.manifest\nApp\n\nsocket,\n480\n4\n\n\nnone\n\n{hosts}")
        };
        assert_eq!(
            hosts(&text("venus.web.telegram.org,flora.web.telegram.org,")),
            ["venus.web.telegram.org", "flora.web.telegram.org"]
        );
        assert!(Manifest::parse(&text("venus.web.telegram.org,")).is_some());
        assert!(hosts(&text("")).is_empty());
        assert!(hosts("ducktape.view.manifest\nApp\n\n\n480\n4\n\n\nnone\n").is_empty());
        for unreadable in [
            "venus.web.telegram.org",
            "Venus.web.telegram.org,",
            "venus.web.telegram.org:443,",
            "*.telegram.org,",
            "127.0.0.1,",
            "a..b,",
            ".a,",
            "a.,",
            "-a.b,",
            "a-.b,",
            "a b,",
            "ok.example,bad host,",
        ] {
            assert!(hosts(&text(unreadable)).is_empty(), "{unreadable:?}");
            assert!(
                Manifest::parse(&text(unreadable)).is_some(),
                "{unreadable:?}"
            );
        }
        assert!(is_host(&format!("{}.b", "a".repeat(63))));
        assert!(!is_host(&format!("{}.b", "a".repeat(64))));
        let long = vec!["a".repeat(63); 4].join(".");
        assert!(!is_host(&long));
        assert!(is_host(&long[..253]));
        assert!(is_host("xn--bcher-kva.example"));
    }

    #[test]
    fn a_manifest_lists_the_extensions_its_view_opens() {
        let base = "ducktape.view.manifest\nApp\n\n\n480\n24\n\n\nnone\n\n\n13\nMonitor";
        assert_eq!(opens(&format!("{base}\ngrida,md,")), ["grida", "md"]);
        assert!(opens(base).is_empty());
        assert!(opens(&format!("{base}\n")).is_empty());
        for unreadable in [
            "grida", "Grida,", ".grida,", "gri da,", "grida,,", "tar.gz,",
        ] {
            assert!(
                opens(&format!("{base}\n{unreadable}")).is_empty(),
                "{unreadable:?}"
            );
        }
        assert!(Manifest::parse(&format!("{base}\ngrida,")).is_some());
        assert_eq!(
            group(&format!("{base}\ngrida,")).as_deref(),
            Some("Monitor")
        );
    }

    #[test]
    fn the_wire_id_is_lowercase_hex() {
        let parse = |id: &str| {
            Manifest::parse(&format!(
                "ducktape.view.manifest\nApp\n\n\n480\n{id}\n\n\nnone\n"
            ))
        };
        assert_eq!(
            parse("0123456789abcdef").unwrap().wire_id,
            "0123456789abcdef"
        );
        assert!(parse("cbf29ce484222325").is_some());
        for invalid in ["", "ABCDEF", "xyz", " 0a", "0a "] {
            assert!(parse(invalid).is_none(), "accepted {invalid:?}");
        }
    }
}
