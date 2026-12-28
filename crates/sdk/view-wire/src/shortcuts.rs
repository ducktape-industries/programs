//! The shortcuts a view hears for itself: its manifest says each of them ([`Declared`]), the app settles
//! the keys in force and tells the view ([`Keyed`]), and both write a key for people one way ([`Signs`]).
use design::sentence::Words;
use gpui::{Keystroke, Modifiers, OperatingSystem};
use serde::{Deserialize, Serialize};

/// What a key does the same in every view that has it, so a person gives it one key for them all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Act {
    Bold,
    Italic,
    Code,
    Find,
}

impl Act {
    pub const ALL: [Self; 4] = [Self::Bold, Self::Italic, Self::Code, Self::Find];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bold => "bold",
            Self::Italic => "italic",
            Self::Code => "code",
            Self::Find => "find",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|known| known.as_str() == name)
    }

    /// What it is called in every view.
    pub const fn name(self) -> Words {
        match self {
            Self::Bold => crate::sentences::bold,
            Self::Italic => crate::sentences::italic,
            Self::Code => crate::sentences::code,
            Self::Find => crate::sentences::find,
        }
    }

    pub const fn keys(self) -> &'static [&'static str] {
        match self {
            Self::Bold => &["secondary-b"],
            Self::Italic => &["secondary-i"],
            Self::Code => &["secondary-e"],
            Self::Find => &["secondary-f"],
        }
    }

    pub const fn typing(self) -> Option<bool> {
        match self {
            Self::Bold | Self::Italic | Self::Code => Some(true),
            Self::Find => None,
        }
    }
}

/// Which shortcut of a view: an act every view shares, or one of its own by an id its program alone knows.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Which {
    Act(Act),
    Own(String),
}

/// The keys one shortcut of the view is heard by now, in gpui's words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keyed {
    pub which: Which,
    pub keys: Vec<String>,
}

/// One shortcut as a manifest says it, heard while the person types, while they do not, or both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declared {
    pub which: Which,
    pub names: Vec<(String, String)>,
    pub part: Option<String>,
    pub keys: Vec<String>,
    pub mac: Option<Vec<String>>,
    pub typing: Option<bool>,
}

impl Declared {
    pub fn of_act(act: Act) -> Self {
        let owned = |(language, name): (&str, &str)| (language.to_owned(), name.to_owned());
        let names = act.name().in_each();
        Self {
            which: Which::Act(act),
            names: names.map(owned).collect(),
            part: None,
            keys: act.keys().iter().map(|key| (*key).into()).collect(),
            mac: None,
            typing: act.typing(),
        }
    }

    pub fn name(&self, wanted: &[String]) -> &str {
        let mut named = self.names.iter().map(|(language, _)| language.as_str());
        let written_in = named.next().unwrap_or_default();
        let offered: Vec<&str> = named.collect();
        let picked = program::abi::locale::pick(wanted, written_in, &offered);
        let name = self.names.iter().find(|(language, _)| language == picked);
        name.map(|(_, name)| name.as_str()).unwrap_or_default()
    }

    pub fn comes_with(&self, command: bool) -> Vec<Keystroke> {
        let keys = match (&self.mac, command) {
            (Some(mac), true) => mac,
            _ => &self.keys,
        };
        keys.iter().filter_map(|key| read(key, command)).collect()
    }

    pub fn meets(&self, other: &Self) -> bool {
        let at_one_time = match (self.typing, other.typing) {
            (Some(one), Some(another)) => one == another,
            _ => true,
        };
        let in_one_part = match (&self.part, &other.part) {
            (Some(one), Some(another)) => one == another,
            _ => true,
        };
        at_one_time & in_one_part
    }
}

pub fn read(key: &str, command: bool) -> Option<Keystroke> {
    let os = match command {
        true => OperatingSystem::Mac,
        false => OperatingSystem::Linux,
    };
    Keystroke::parse_with_os(key, os).ok()
}

pub fn is_the_press(key: &Keystroke, pressed: &Keystroke) -> bool {
    (key.key == pressed.key) & (key.modifiers == pressed.modifiers)
}

pub const fn is_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !matches!(bytes[i], b'a'..=b'z' | b'0'..=b'9' | b'-' | b'/') {
            return false;
        }
        i += 1;
    }
    !bytes.is_empty()
}

pub const fn is_one_line(words: &str) -> bool {
    !words.is_empty() & !crate::manifest::has_control(words)
}

pub const fn is_held_with_another(key: &str) -> bool {
    let bytes = key.as_bytes();
    let mut at = 0;
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'-' {
            let is_shift = says_shift(bytes, at, i);
            if (i > at) & !is_shift {
                return true;
            }
            at = i + 1;
        }
        i += 1;
    }
    false
}

const fn says_shift(bytes: &[u8], from: usize, to: usize) -> bool {
    let shift = b"shift";
    if to - from != shift.len() {
        return false;
    }
    let mut i = 0;
    while i < shift.len() {
        if bytes[from + i] != shift[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// How a keyboard's keys are written for the person at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signs {
    Mac,
    /// A Mac's in a browser, which hands ⌘ on as `ctrl` and ⌃ as `cmd`.
    MacPage,
    /// Words, as on every other keyboard.
    Words,
}

impl Signs {
    pub fn of(command: bool, mac: bool) -> Self {
        match (command, mac) {
            (true, _) => Self::Mac,
            (false, true) => Self::MacPage,
            (false, false) => Self::Words,
        }
    }

    pub fn are_a_macs(self) -> bool {
        matches!(self, Self::Mac | Self::MacPage)
    }

    pub fn says(self, key: &Keystroke) -> String {
        format!("{}{}", self.held(key.modifiers), self.cap(&key.key))
    }

    pub fn held(self, modifiers: Modifiers) -> String {
        let Modifiers {
            control,
            alt,
            shift,
            platform,
            ..
        } = modifiers;
        let named = match self {
            Self::Mac => [(control, "⌃"), (alt, "⌥"), (platform, "⌘"), (shift, "⇧")],
            Self::MacPage => [(platform, "⌃"), (alt, "⌥"), (control, "⌘"), (shift, "⇧")],
            Self::Words => [
                (control, "Ctrl "),
                (alt, "Alt "),
                (platform, "Super "),
                (shift, "Shift "),
            ],
        };
        let held = named.into_iter().filter(|(is_held, _)| *is_held);
        held.map(|(_, name)| name).collect()
    }

    pub fn cap(self, key: &str) -> String {
        let named = match (key, self.are_a_macs()) {
            ("left", _) => "←",
            ("right", _) => "→",
            ("up", _) => "↑",
            ("down", _) => "↓",
            ("enter", true) => "↩",
            ("backspace", true) => "⌫",
            ("delete", true) => "⌦",
            ("escape", _) => "Esc",
            ("pageup", _) => "Page Up",
            ("pagedown", _) => "Page Down",
            _ => return capital(key),
        };
        named.to_owned()
    }
}

pub fn capital(key: &str) -> String {
    let mut letters = key.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(part: Option<&str>, typing: Option<bool>) -> Declared {
        Declared {
            which: Which::Own("pen".into()),
            names: vec![("en".into(), "Pen".into()), ("ko".into(), "펜".into())],
            part: part.map(str::to_owned),
            keys: vec!["secondary-d".into()],
            mac: Some(vec!["cmd-shift-d".into()]),
            typing,
        }
    }

    #[test]
    fn two_shortcuts_meet_where_one_press_could_be_both() {
        let anywhere = own(None, None);
        let written = own(None, Some(true));
        let at_rest = own(Some("paper"), Some(false));
        let elsewhere = own(Some("gallery"), Some(false));
        assert!(anywhere.meets(&written) & written.meets(&anywhere));
        assert!(anywhere.meets(&at_rest) & anywhere.meets(&elsewhere));
        assert!(!written.meets(&at_rest), "never at one time");
        assert!(!at_rest.meets(&elsewhere), "never in one part");
    }

    #[test]
    fn a_name_is_said_in_the_readers_language_or_as_it_was_written() {
        let pen = own(None, None);
        let wants = |tags: &[&str]| tags.iter().map(|tag| (*tag).to_owned()).collect::<Vec<_>>();
        assert_eq!(pen.name(&wants(&["ko-KR", "en"])), "펜");
        assert_eq!(pen.name(&wants(&["fr"])), "Pen");
        assert_eq!(pen.name(&[]), "Pen");
    }

    #[test]
    fn a_mac_has_keys_of_its_own_where_the_view_says_so() {
        let pen = own(None, None);
        let says = |command, signs: Signs| {
            let keys = pen.comes_with(command);
            keys.iter().map(|key| signs.says(key)).collect::<Vec<_>>()
        };
        assert_eq!(says(false, Signs::Words), ["Ctrl D"]);
        assert_eq!(says(true, Signs::Mac), ["⌘⇧D"]);
        let bold = Declared::of_act(Act::Bold);
        assert_eq!(Signs::Mac.says(&bold.comes_with(true)[0]), "⌘B");
        assert_eq!(Signs::MacPage.says(&bold.comes_with(false)[0]), "⌘B");
    }

    #[test]
    fn a_key_held_with_nothing_or_with_shift_alone_types() {
        for types in [
            "d",
            "+",
            "-",
            "!",
            "space",
            "backspace",
            "shift-1",
            "shift--",
        ] {
            assert!(!is_held_with_another(types), "{types}");
        }
        for held in ["secondary-d", "alt--", "ctrl-shift-k", "shift-cmd-k"] {
            assert!(is_held_with_another(held), "{held}");
        }
    }

    #[test]
    fn an_id_is_lowercase_words() {
        assert!(is_id("tool/pen-2"));
        for not in ["", "Pen", "a b", "펜", "a,b"] {
            assert!(!is_id(not), "{not:?}");
        }
    }
}
