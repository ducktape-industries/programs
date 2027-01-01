//! Static metadata for a ducktape view. Parsing never instantiates or runs a view.

use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

#[cfg(feature = "manifest")]
use crate::menus::{HelpSection, Menu, MenuRow};
use crate::methods::Capability;
#[cfg(feature = "says")]
use crate::shortcuts::is_one_line;
#[cfg(feature = "manifest")]
use crate::shortcuts::{Act, Declared};

#[cfg(any(feature = "says", test))]
use program::view::SAYS_LINE;
pub use program::view::{ANSWERS_MANIFEST_SECTION, MANIFEST_SECTION, NOTIFIER_MANIFEST_SECTION};

/// The manifest's lines, in order: what `export_view!` writes and
/// [`Manifest::parse`] reads, listed in `tests/golden/schema.txt` so a
/// line added or moved shows there like any other shape. `targets`, `hosts`, `stills` and `acts`
/// are places nothing is written in or read from any more: views built earlier wrote there.
pub const LINES: [&str; 31] = [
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
    "places",
    "shortcuts",
    "starts",
    "notices",
    "shared_lanes",
    "says",
    "menus",
    "help",
    "over_all",
    "spots",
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
    #[serde(deserialize_with = "capabilities_each_once")]
    pub capabilities: Vec<Capability>,
    pub min_width: u32,
    // Line 7, read past and meaning nothing: a view addresses any
    // program. Views built before J-054 listed programs there; one
    // built since writes it empty.
    pub targets: Vec<String>,
    pub icon: String,
    #[serde(default)]
    pub tint: Tint,
    /// The width, in logical px, a desk window holding the view opens at;
    /// none for the app's own share of the desk.
    pub width: Option<u32>,
}

fn capabilities_each_once<'de, D>(deserializer: D) -> Result<Vec<Capability>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    crate::codec::kinds(deserializer).map(each_once)
}

fn each_once(named: Vec<Capability>) -> Vec<Capability> {
    let mut once = Vec::with_capacity(named.len());
    for capability in named {
        if !once.contains(&capability) {
            once.push(capability);
        }
    }
    once
}

/// The colour a view asks its tile in, where a list of programs shows it: a
/// name from this closed set, never a value. The design crate owns what each
/// name looks like, in the light and in the dark (`design::tile`), and the app
/// and every view draw it from there, so a view picks a meaning and its tile
/// stays legible beside the others. `None`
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

pub fn doorless(text: &str) -> bool {
    text.split('\n').nth(20) == Some("1")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub route: String,
    pub icon: String,
    pub name: String,
}

pub fn places(text: &str) -> Vec<Place> {
    let listed = text
        .split('\n')
        .nth(21)
        .and_then(comma_terminated_items)
        .unwrap_or_default();
    let read: Option<Vec<Place>> = (listed.iter())
        .map(|place| {
            let (route, rest) = place.split_once(' ')?;
            let (icon, name) = rest.split_once(' ')?;
            is_place(route, icon, name).then(|| Place {
                route: route.to_owned(),
                icon: icon.to_owned(),
                name: name.to_owned(),
            })
        })
        .collect();
    read.unwrap_or_default()
}

/// The names under the program's own of its halo lanes that other programs' views may follow
/// (`lane.follow`). Who hears what there stays the program's to judge.
pub fn shared_lanes(text: &str) -> Vec<String> {
    let listed = text
        .split('\n')
        .nth(25)
        .and_then(comma_terminated_items)
        .unwrap_or_default();
    match listed.iter().all(|name| is_shared_lane(name)) {
        true => listed.into_iter().map(str::to_owned).collect(),
        false => Vec::new(),
    }
}

/// A name with no `/` in it: whoever follows a lane reads its program before the last one.
pub const fn is_shared_lane(name: &str) -> bool {
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'/' {
            return false;
        }
        i += 1;
    }
    is_creates_label(name)
}

pub const fn is_place(route: &str, icon: &str, name: &str) -> bool {
    is_place_word(route) && is_place_word(icon) && is_icon(icon) && is_creates_label(name)
}

const fn is_place_word(word: &str) -> bool {
    let bytes = word.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if matches!(bytes[i], b',' | b' ') {
            return false;
        }
        i += 1;
    }
    !bytes.is_empty() && !has_control(word)
}

/// The link path a network's first window opens beside the app's own help, which the view in its
/// `sidebar` role names: a program (`@owner/name`) and what of it to show, none for nothing.
pub fn starts(text: &str) -> Option<String> {
    let line = text.split('\n').nth(23).unwrap_or_default();
    is_start(line).then(|| line.to_owned())
}

pub const fn is_start(path: &str) -> bool {
    is_place_word(path)
}

/// The link path of the view that lists the person's notices on a network, which the view in its
/// `sidebar` role names: a program (`@owner/name`) the network lists. None has the app seat its own.
pub fn notices(text: &str) -> Option<String> {
    let line = text.split('\n').nth(24).unwrap_or_default();
    is_start(line).then(|| line.to_owned())
}

/// The link path of the view that stays over every screen of a network, which the view in its
/// `sidebar` role names: a program (`@owner/name`) the network lists. None has nothing stand there.
pub fn over_all(text: &str) -> Option<String> {
    let line = text.split('\n').nth(29).unwrap_or_default();
    is_start(line).then(|| line.to_owned())
}

/// A place of the app's screens, beside the sidebar itself, that the view in a network's `sidebar` role
/// fills with a page of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// An empty tab.
    NewTab,
}

impl Spot {
    pub const fn word(self) -> &'static str {
        match self {
            Self::NewTab => "new_tab",
        }
    }
}

/// The route of its own page that the view in a network's `sidebar` role shows at `at`. None leaves the
/// place to the app. It names no program: the page is drawn of `slot.*`, which is the sidebar's alone.
/// A place this build does not know is read past.
pub fn spot(text: &str, at: Spot) -> Option<String> {
    let listed = (text.split('\n').nth(30)).and_then(comma_terminated_items)?;
    let mut named = listed.into_iter().filter_map(|spot| spot.split_once(' '));
    let (_, route) = named.find(|(word, _)| *word == at.word())?;
    is_place_word(route).then(|| route.to_owned())
}

pub const fn is_route(route: &str) -> bool {
    is_place_word(route)
}

/// What a line that is a JSON list holds, an entry this build cannot read left out.
#[cfg(feature = "manifest")]
fn listed<T: serde::de::DeserializeOwned>(text: &str, line: usize) -> impl Iterator<Item = T> {
    let line = text.split('\n').nth(line).unwrap_or_default();
    let entries: Vec<serde_json::Value> = serde_json::from_str(line).unwrap_or_default();
    let read = |entry| serde_json::from_value(entry).ok();
    entries.into_iter().filter_map(read)
}

#[cfg(feature = "manifest")]
pub fn shortcuts(text: &str) -> Vec<Declared> {
    let mut read: Vec<Declared> = Vec::new();
    for shortcut in listed(text, 22).filter_map(declared) {
        if read.iter().all(|one| one.which != shortcut.which) {
            read.push(shortcut);
        }
    }
    read
}

/// The rows the view puts in the app's menus, in its order. One of a menu this build has not is left
/// out, and so is one whose menu and route a row before it has.
#[cfg(feature = "manifest")]
pub fn menus(text: &str) -> Vec<MenuRow> {
    #[derive(Deserialize)]
    struct Row {
        menu: String,
        #[serde(default)]
        card: bool,
        #[serde(default)]
        route: String,
        icon: String,
        name: String,
        about: Option<String>,
    }
    let row = |row: Row| {
        let menu = Menu::parse(&row.menu)?;
        let are_lines = (row.about.iter().chain([&row.name])).all(|text| is_one_line(text));
        let is_read = is_menu_row(&row.route, &row.icon) & are_lines;
        is_read.then(|| MenuRow {
            menu,
            card: row.card,
            route: Some(row.route).filter(|route| !route.is_empty()),
            icon: row.icon,
            name: row.name,
            about: row.about,
        })
    };
    let mut read: Vec<MenuRow> = Vec::new();
    for row in listed(text, 27).filter_map(row) {
        let is_same = |one: &MenuRow| (one.menu, &one.route) == (row.menu, &row.route);
        if !read.iter().any(is_same) {
            read.push(row);
        }
    }
    read
}

/// A row's route, empty for the view's front, and its icon.
pub const fn is_menu_row(route: &str, icon: &str) -> bool {
    (route.is_empty() || is_place_word(route)) && is_place_word(icon) && is_icon(icon)
}

/// The view's sections of the app's help, in its order.
#[cfg(feature = "manifest")]
pub fn help(text: &str) -> Vec<HelpSection> {
    #[derive(Deserialize)]
    struct Section {
        title: String,
        says: Vec<String>,
    }
    let section = |Section { title, says }: Section| {
        let are_lines = (says.iter().chain([&title])).all(|text| is_one_line(text));
        (!says.is_empty() & are_lines).then_some(HelpSection { title, says })
    };
    listed(text, 28).filter_map(section).collect()
}

#[cfg(feature = "manifest")]
#[derive(Deserialize)]
struct Said {
    act: Option<String>,
    id: Option<String>,
    #[serde(default)]
    name: Vec<(String, String)>,
    part: Option<String>,
    #[serde(default)]
    keys: Vec<String>,
    mac: Option<Vec<String>>,
    typing: Option<bool>,
}

#[cfg(feature = "manifest")]
fn declared(said: Said) -> Option<Declared> {
    use crate::shortcuts::{Which, is_held_with_another, is_id, read};
    if let Some(act) = said.act {
        return Act::parse(&act).map(Declared::of_act);
    }
    let id = said.id.filter(|id| is_id(id))?;
    let is_heard_at_rest = said.typing == Some(false);
    let is_key = |key: &String| {
        let types = !is_held_with_another(key);
        read(key, false).is_some() & (is_heard_at_rest | !types)
    };
    let mut every_key = said.keys.iter().chain(said.mac.iter().flatten());
    let mut names = said.name.iter();
    let is_named = !said.name.is_empty() & names.all(|(_, name)| is_one_line(name));
    let is_read = is_named & every_key.all(is_key);
    is_read.then_some(Declared {
        which: Which::Own(id),
        names: said.name,
        part: said.part,
        keys: said.keys,
        mac: said.mac,
        typing: said.typing,
    })
}

/// What a manifest shows a reader, each text a sentence of the pack its crate keeps for it: `of` is what a network knows
/// that pack by ([`crate::methods::WordsWanted::of`]).
#[cfg(feature = "says")]
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Says {
    pub of: String,
    pub texts: Vec<SaidText>,
}

/// One text by its name in the pack, and its line in each language the view brings, by the language's tag.
#[cfg(feature = "says")]
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, BorshSerialize, BorshDeserialize)]
pub struct SaidText {
    pub name: String,
    pub lines: Vec<(String, String)>,
}

#[cfg(feature = "says")]
impl SaidText {
    pub fn line(&self, language: &str) -> Option<&str> {
        let (_, line) = self.lines.iter().find(|(tag, _)| tag == language)?;
        Some(line)
    }
}

#[cfg(feature = "says")]
impl Says {
    /// The text another line of the manifest writes as `english`.
    pub fn text(&self, english: &str) -> Option<&SaidText> {
        self.texts
            .iter()
            .find(|text| text.line("en") == Some(english))
    }
}

#[cfg(feature = "says")]
pub fn says(text: &str) -> Says {
    let line = text.split('\n').nth(SAYS_LINE).unwrap_or_default();
    let mut says: Says = serde_json::from_str(line).unwrap_or_default();
    let reads = |text: &SaidText| text.lines.iter().all(|(_, line)| is_one_line(line));
    says.texts.retain(reads);
    says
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

pub(crate) const fn has_control(text: &str) -> bool {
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
pub fn read_answers_manifest(bytes: &[u8]) -> Option<Manifest> {
    Manifest::parse(section_text(bytes, ANSWERS_MANIFEST_SECTION)?)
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
pub fn read_doorless(bytes: &[u8]) -> bool {
    manifest_section_text(bytes).is_some_and(doorless)
}

#[cfg(feature = "manifest")]
pub fn read_places(bytes: &[u8]) -> Vec<Place> {
    manifest_section_text(bytes).map(places).unwrap_or_default()
}

#[cfg(feature = "manifest")]
pub fn read_shortcuts(bytes: &[u8]) -> Vec<Declared> {
    manifest_section_text(bytes)
        .map(shortcuts)
        .unwrap_or_default()
}

#[cfg(feature = "manifest")]
pub fn read_shared_lanes(bytes: &[u8]) -> Vec<String> {
    manifest_section_text(bytes)
        .map(shared_lanes)
        .unwrap_or_default()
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
            capabilities: each_once(capabilities),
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
    fn a_view_module_carries_the_manifest_of_each_part_in_a_section_of_its_own() {
        let custom = |name: &str, text: &[u8]| {
            let mut section = vec![0, (1 + name.len() + text.len()) as u8, name.len() as u8];
            section.extend_from_slice(name.as_bytes());
            section.extend_from_slice(text);
            section
        };
        let view = b"ducktape.view.manifest\nSized\n\n\n640\n0123abcd\n\n\nnone\n";
        let notifier = b"ducktape.view.manifest\nNotices\n\n\n640\n0123abcd\n\n\nnone\n";
        let answers = b"ducktape.view.manifest\nAnswers\n\n\n640\n0123abcd\n\n\nnone\n";
        let mut bytes = b"\0asm\x01\0\0\0".to_vec();
        bytes.extend_from_slice(&custom(MANIFEST_SECTION, view));
        assert!(read_notifier_manifest(&bytes).is_none());
        assert!(read_answers_manifest(&bytes).is_none());
        bytes.extend_from_slice(&custom(NOTIFIER_MANIFEST_SECTION, notifier));
        bytes.extend_from_slice(&custom(ANSWERS_MANIFEST_SECTION, answers));
        assert_eq!(read_manifest(&bytes).unwrap().name, "Sized");
        assert_eq!(read_notifier_manifest(&bytes).unwrap().name, "Notices");
        assert_eq!(read_answers_manifest(&bytes).unwrap().name, "Answers");
        let alone = [
            &b"\0asm\x01\0\0\0"[..],
            &custom(NOTIFIER_MANIFEST_SECTION, notifier),
        ]
        .concat();
        assert!(read_manifest(&alone).is_none());
    }

    #[cfg(feature = "manifest")]
    #[test]
    fn a_shortcut_that_does_not_read_is_left_out_alone() {
        use crate::shortcuts::Which;
        let read = |line: &str| shortcuts(&format!("{}{line}\n", "\n".repeat(22)));
        let every = read(concat!(
            r#"[{"act":"bold"},{"act":"dance"},7,"#,
            r#"{"id":"pen","name":[["en","Pen, \"fine\""],["ko","펜"]],"part":"paper","keys":["d",","],"typing":false,"later":1},"#,
            r#"{"id":"pen","name":[["en","Again"]],"keys":["secondary-p"]},"#,
            r#"{"id":"Loud","name":[["en","Loud"]]},{"id":"nameless","keys":["secondary-p"]},"#,
            r#"{"id":"types","name":[["en","Types"]],"keys":["t"]},"#,
            r#"{"id":"lines","name":[["en","Two\nlines"]],"keys":["secondary-l"]},"#,
            r#"{"id":"close","name":[["en","Close"]],"mac":["secondary-["]}]"#,
        ));
        let which: Vec<Which> = every.iter().map(|one| one.which.clone()).collect();
        let own = |id: &str| Which::Own(id.to_owned());
        assert_eq!(which, [Which::Act(Act::Bold), own("pen"), own("close")]);
        assert_eq!(every[0], Declared::of_act(Act::Bold));
        let pen = &every[1];
        assert_eq!(
            (pen.name(&[]), &*pen.keys),
            ("Pen, \"fine\"", &["d".to_owned(), ",".to_owned()][..])
        );
        assert_eq!(
            (pen.part.as_deref(), pen.typing),
            (Some("paper"), Some(false))
        );
        assert_eq!(every[2].comes_with(false), []);
        assert_eq!(every[2].comes_with(true).len(), 1);
        for none in ["", "[", "{}", "null"] {
            assert_eq!(read(none), [], "{none:?}");
        }
        assert_eq!(shortcuts("ducktape.view.manifest\nSized\n"), []);
    }

    #[cfg(feature = "manifest")]
    #[test]
    fn a_menu_row_or_a_part_of_help_that_does_not_read_is_left_out_alone() {
        let line = |at: usize, line: &str| format!("{}{line}\n", "\n".repeat(at));
        let rows = |said: &str| menus(&line(27, said));
        let every = rows(concat!(
            r#"[{"menu":"account","route":"invites","icon":"icons/user-plus.svg","#,
            r#""name":"Invite someone…","about":"A link.","later":1},"#,
            r#"{"menu":"tray","icon":"icons/a.svg","name":"A menu to come"},7,"#,
            r#"{"menu":"account","route":"invites","icon":"icons/a.svg","name":"Again"},"#,
            r#"{"menu":"account","route":"a b","icon":"icons/a.svg","name":"Two words"},"#,
            r#"{"menu":"account","route":"none","icon":"","name":"No icon"},"#,
            r#"{"menu":"account","route":"mute","icon":"icons/a.svg","name":""},"#,
            r#"{"menu":"network","icon":"icons/a.svg","name":"Network settings"}]"#,
        ));
        let row =
            |menu, route: Option<&str>, icon: &str, name: &str, about: Option<&str>| MenuRow {
                menu,
                card: false,
                route: route.map(str::to_owned),
                icon: icon.to_owned(),
                name: name.to_owned(),
                about: about.map(str::to_owned),
            };
        let read = [
            row(
                Menu::Account,
                Some("invites"),
                "icons/user-plus.svg",
                "Invite someone…",
                Some("A link."),
            ),
            row(Menu::Network, None, "icons/a.svg", "Network settings", None),
        ];
        assert_eq!(every, read);

        let parts = |said: &str| help(&line(28, said));
        let every = parts(concat!(
            r#"[{"title":"The sidebar","says":["Now is first.","Desk is next."]},"#,
            r#"{"title":"Silent","says":[]},{"says":["Untitled"]},"#,
            r#"{"title":"Two\nlines","says":["Words"]}]"#,
        ));
        let read = HelpSection {
            title: "The sidebar".into(),
            says: vec!["Now is first.".into(), "Desk is next.".into()],
        };
        assert_eq!(every, [read]);

        let built_before = "ducktape.view.manifest\nSized\n";
        for none in ["", "[", "{}", "null"] {
            assert_eq!((rows(none), parts(none)), (vec![], vec![]), "{none:?}");
        }
        assert_eq!((menus(built_before), help(built_before)), (vec![], vec![]));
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
    fn a_manifest_that_names_a_capability_twice_reads_as_naming_it_once() {
        let text = "ducktape.view.manifest\nApp\n\nlink,clock,link,\n480\n7\n\n\nnone\n";
        let read = Manifest::parse(text).unwrap();
        let once = [Capability::Link, Capability::Clock];
        assert_eq!(read.capabilities, once);
        let twice = Manifest {
            capabilities: vec![Capability::Link, Capability::Clock, Capability::Link],
            ..read
        };
        let told: Manifest = crate::decode(&crate::encode(&twice)).unwrap();
        assert_eq!(told.capabilities, once);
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
        assert_eq!(order(&format!("{base}\n1")), Some(2));
        assert!(Manifest::parse(&format!("{base}\n1")).is_some());
    }

    #[test]
    fn a_manifest_lists_the_places_its_view_offers_and_an_unreadable_line_lists_none() {
        let base =
            "ducktape.view.manifest\nApp\n\n\n320\n92\n\n\nnone\n420\n\n13\n\n\n780\n2\n\n\n\n\n";
        let text =
            format!("{base}\ndesk icons/house.svg Desk,all icons/grid.svg All things,\nlater");
        let place = |route: &str, icon: &str, name: &str| Place {
            route: route.to_owned(),
            icon: icon.to_owned(),
            name: name.to_owned(),
        };
        assert_eq!(
            places(&text),
            [
                place("desk", "icons/house.svg", "Desk"),
                place("all", "icons/grid.svg", "All things"),
            ]
        );
        assert!(!doorless(&text));
        assert!(Manifest::parse(&text).is_some());
        assert!(places(base).is_empty());
        assert!(places(&format!("{base}\n")).is_empty());
        for unreadable in [
            "desk",
            "desk icons/house.svg Desk",
            "desk icons/house.svg,",
            "desk  Desk,",
            " icons/house.svg Desk,",
            "desk icons/house.svg Desk,all,",
        ] {
            assert!(
                places(&format!("{base}\n{unreadable}")).is_empty(),
                "{unreadable:?}"
            );
        }
    }

    #[cfg(feature = "manifest")]
    #[test]
    fn a_manifest_says_its_texts_in_each_language_its_view_brings() {
        let base = "ducktape.view.manifest\nChat\nRooms, and calls.\n\n320\n123\n\n\nnone\n420\n\n13\nMonitor\n\n780\n2\n\nChat,\n\n\n\ndesk icons/house.svg Desk,\n\n\n\nfeed,";
        let line = r#"{"of":"chat-view/manifest","texts":[{"name":"chat","lines":[["en","Chat"],["ko","채팅"]]},{"name":"desk","lines":[["en","Desk"],["ko","two\nlines"]]},{"name":"rooms","lines":[["en","Rooms, and calls."]],"later":1}],"later":[]}"#;
        let text = format!("{base}\n{line}\nlater");
        let read = says(&text);
        assert_eq!(read.of, "chat-view/manifest");
        let chat = read.text("Chat").unwrap();
        assert_eq!((&*chat.name, chat.line("ko")), ("chat", Some("채팅")));
        assert_eq!(chat.line("ja"), None);
        assert_eq!(read.text("Rooms, and calls.").unwrap().line("ko"), None);
        assert_eq!(
            read.text("Desk"),
            None,
            "a line that is no line leaves its text out"
        );
        assert_eq!(
            read.text("채팅"),
            None,
            "a text is found by its English alone"
        );
        assert_eq!(shared_lanes(&text), shared_lanes(base));
        assert_eq!(Manifest::parse(&text), Manifest::parse(base));
        for unreadable in ["", "{", "[]", r#"{"of":"chat-view/manifest"}"#] {
            assert_eq!(
                says(&format!("{base}\n{unreadable}")),
                Says::default(),
                "{unreadable:?}"
            );
        }
        assert_eq!(says(base), Says::default());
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
    fn a_program_reads_a_title_from_the_lines_a_manifest_has_it_in() {
        assert_eq!(
            [LINES[program::view::NAME_LINE], LINES[SAYS_LINE]],
            ["name", "says"]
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
