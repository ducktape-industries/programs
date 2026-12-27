//! The shortcuts a view hears for itself, each a const named once: [`View::SHORTCUTS`](crate::View::SHORTCUTS)
//! says them to the app, which settles their keys, and every listener, field and tip reads the keys in force here.
use gpui::{KeyDownEvent, Keystroke, SharedString};

use crate::context::AppState;
use crate::interactivity::EventListener;
use crate::wire::KeyClaim;
use crate::wire::keyboard::KeyState;
use crate::wire::shortcuts::{
    Act, Keyed, Signs, Which, is_held_with_another, is_id, is_one_line, is_the_press, read,
};
use crate::{App, Window, Words};

/// A shortcut of a view: what it does by language, the keys it comes with and when it is heard.
#[derive(Clone, Copy, Debug)]
pub struct Shortcut {
    id: Id,
    name: Words,
    part: Option<&'static str>,
    keys: &'static [&'static str],
    mac: Option<&'static [&'static str]>,
    typing: Option<bool>,
}

#[derive(Clone, Copy, Debug)]
enum Id {
    Act(Act),
    Own(&'static str),
}

impl PartialEq for Shortcut {
    fn eq(&self, other: &Self) -> bool {
        match (self.id, other.id) {
            (Id::Act(one), Id::Act(another)) => one == another,
            (Id::Own(one), Id::Own(another)) => one == another,
            _ => false,
        }
    }
}

impl Shortcut {
    pub const BOLD: Self = Self::of(Act::Bold);
    pub const ITALIC: Self = Self::of(Act::Italic);
    pub const CODE: Self = Self::of(Act::Code);
    pub const FIND: Self = Self::of(Act::Find);

    const fn of(act: Act) -> Self {
        let [(_, english), (_, korean)] = act.names();
        Self {
            id: Id::Act(act),
            name: Words::new(english, korean),
            part: None,
            keys: act.keys(),
            mac: None,
            typing: act.typing(),
        }
    }

    pub const fn new(id: &'static str, name: Words, keys: &'static [&'static str]) -> Self {
        assert!(
            is_id(id),
            "a shortcut's id is lowercase letters, digits, - and / (tool/pen)"
        );
        Self {
            id: Id::Own(id),
            name,
            part: None,
            keys,
            mac: None,
            typing: None,
        }
    }

    pub const fn on_a_mac(mut self, keys: &'static [&'static str]) -> Self {
        self.mac = Some(keys);
        self
    }

    pub const fn while_typing(mut self) -> Self {
        self.typing = Some(true);
        self
    }

    pub const fn while_not_typing(mut self) -> Self {
        self.typing = Some(false);
        self
    }

    pub const fn in_part(mut self, part: &'static str) -> Self {
        self.part = Some(part);
        self
    }

    pub fn called(&self) -> &'static str {
        self.name.said()
    }

    pub fn is_pressed(&self, press: &Keystroke, cx: &App) -> bool {
        let is_typed = self.is_for_rest() & cx.inner.typing.get();
        !is_typed & self.keys(cx).iter().any(|key| is_the_press(key, press))
    }

    pub fn is_let_go(&self, key: &Keystroke, cx: &App) -> bool {
        self.keys(cx).iter().any(|its| its.key == key.key)
    }

    pub fn is_claimed(&self, key: &KeyState, cx: &App) -> bool {
        let mut claims = self.claims(cx).into_iter();
        claims.any(|claim| (claim.key == key.key) & (claim.modifiers == key.modifiers))
    }

    pub fn claims(&self, cx: &App) -> Vec<KeyClaim> {
        let claims = self.keys(cx).into_iter().map(|key| {
            let state = KeyState::from(&key);
            KeyClaim {
                key: state.key,
                modifiers: state.modifiers,
                command: false,
            }
        });
        claims.filter(|claim| !claim.engine_owned()).collect()
    }

    pub fn said(&self, cx: &App) -> Option<String> {
        self.keys(cx).first().map(|key| cx.key_said(key))
    }

    pub fn tip(&self, says: &str, cx: &App) -> String {
        tipped(says, self.said(cx))
    }

    pub fn keys(&self, cx: &App) -> Vec<Keystroke> {
        let command = cx.inner.command_keys.get().unwrap_or_default();
        let written = self.written(&cx.inner);
        written
            .iter()
            .filter_map(|key| read(key, command))
            .collect()
    }

    pub(crate) fn written(&self, app: &AppState) -> Vec<SharedString> {
        let declared = app.declares.get();
        debug_assert!(
            declared.is_none_or(|declared| declared.contains(self)),
            "{self:?} is heard and is not in the view's SHORTCUTS: nobody could see or change it"
        );
        let Some(command) = app.command_keys.get() else {
            return Vec::new();
        };
        if let Some(keyed) = self.told(&app.shortcuts.borrow()) {
            return keyed.keys.iter().map(SharedString::from).collect();
        }
        let keys = match self.mac {
            Some(mac) if command => mac,
            _ => self.keys,
        };
        keys.iter().copied().map(SharedString::from).collect()
    }

    fn told<'a>(&self, told: &'a [Keyed]) -> Option<&'a Keyed> {
        told.iter().find(|keyed| match (&keyed.which, self.id) {
            (Which::Act(act), Id::Act(own)) => *act == own,
            (Which::Own(id), Id::Own(own)) => id == own,
            _ => false,
        })
    }

    pub(crate) fn is_for_rest(&self) -> bool {
        self.typing == Some(false)
    }

    pub(crate) fn keyed(&self, keys: &[&str]) -> Keyed {
        let which = match self.id {
            Id::Act(act) => Which::Act(act),
            Id::Own(id) => Which::Own(id.to_owned()),
        };
        let keys = keys.iter().map(|key| (*key).to_owned()).collect();
        Keyed { which, keys }
    }

    #[cfg(test)]
    pub(crate) fn declared(&self) -> crate::wire::shortcuts::Declared {
        use crate::wire::shortcuts::Declared;
        let owned = |keys: &[&str]| keys.iter().map(|key| (*key).to_owned()).collect();
        match self.id {
            Id::Act(act) => Declared::of_act(act),
            Id::Own(id) => Declared {
                which: Which::Own(id.to_owned()),
                names: (self.name.each())
                    .map(|(tongue, name)| (tongue.tag().to_owned(), name.to_owned()))
                    .into(),
                part: self.part.map(str::to_owned),
                keys: owned(self.keys),
                mac: self.mac.map(owned),
                typing: self.typing,
            },
        }
    }
}

impl App {
    pub fn key_said(&self, key: &Keystroke) -> String {
        let command = self.inner.command_keys.get().unwrap_or_default();
        Signs::of(command, self.inner.mac_signs.get()).says(key)
    }

    pub fn tip(&self, says: &str, written: &str) -> String {
        let command = self.inner.command_keys.get();
        let key = command.and_then(|command| read(written, command));
        tipped(says, key.map(|key| self.key_said(&key)))
    }
}

fn tipped(says: &str, key: Option<String>) -> String {
    match key {
        Some(key) => format!("{says} ({key})"),
        None => says.to_owned(),
    }
}

/// From where on the way to what holds the keyboard an element hears a shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hears {
    /// As the press comes up from inside it, unless something there took it.
    Within,
    /// Ahead of all that is inside it.
    First,
    /// While it holds the keyboard itself.
    Itself,
}

pub(crate) struct Heard {
    pub(crate) shortcut: Shortcut,
    pub(crate) hears: Hears,
    pub(crate) listener: EventListener<KeyDownEvent>,
}

impl Heard {
    pub(crate) fn listener(self) -> EventListener<KeyDownEvent> {
        let Self {
            shortcut,
            hears,
            listener,
        } = self;
        Box::new(move |event, window: &mut Window, cx| {
            let is_out_of_reach = (hears == Hears::Itself) & window.key_from_inside();
            if !is_out_of_reach & shortcut.is_pressed(&event.keystroke, cx) {
                listener(event, window, cx);
            }
        })
    }
}

/// The manifest's line of shortcuts, written into `out` or, without one, only measured.
pub(crate) struct Line<'a> {
    pub(crate) out: Option<&'a mut [u8]>,
    pub(crate) at: usize,
}

impl Line<'_> {
    pub(crate) const fn write(mut self, shortcuts: &[Shortcut]) -> usize {
        if shortcuts.is_empty() {
            return self.at;
        }
        self.put(b"[");
        let mut i = 0;
        while i < shortcuts.len() {
            assert!(
                !is_said_before(shortcuts, i),
                "SHORTCUTS says each shortcut once"
            );
            if i > 0 {
                self.put(b",");
            }
            self.entry(&shortcuts[i]);
            i += 1;
        }
        self.put(b"]");
        self.at
    }

    const fn entry(&mut self, shortcut: &Shortcut) {
        let id = match shortcut.id {
            Id::Act(act) => {
                self.put(b"{");
                self.member("act");
                self.quoted(act.as_str());
                self.put(b"}");
                return;
            }
            Id::Own(id) => id,
        };
        self.put(b"{");
        self.member("id");
        self.quoted(id);
        self.put(b",");
        self.member("name");
        self.put(b"[");
        let names = shortcut.name.each();
        let mut i = 0;
        while i < names.len() {
            let (tongue, name) = names[i];
            if i > 0 {
                self.put(b",");
            }
            self.put(b"[");
            self.quoted(tongue.tag());
            self.put(b",");
            self.quoted(name);
            self.put(b"]");
            i += 1;
        }
        self.put(b"]");
        if let Some(part) = shortcut.part {
            self.put(b",");
            self.member("part");
            self.quoted(part);
        }
        let may_type = matches!(shortcut.typing, Some(false));
        self.put(b",");
        self.member("keys");
        self.keys(shortcut.keys, may_type);
        if let Some(mac) = shortcut.mac {
            self.put(b",");
            self.member("mac");
            self.keys(mac, may_type);
        }
        if let Some(typing) = shortcut.typing {
            self.put(b",");
            self.member("typing");
            match typing {
                true => self.put(b"true"),
                false => self.put(b"false"),
            }
        }
        self.put(b"}");
    }

    const fn keys(&mut self, keys: &[&str], may_type: bool) {
        self.put(b"[");
        let mut i = 0;
        while i < keys.len() {
            assert!(
                may_type || is_held_with_another(keys[i]),
                "a key that types is heard only `while_not_typing`"
            );
            if i > 0 {
                self.put(b",");
            }
            self.quoted(keys[i]);
            i += 1;
        }
        self.put(b"]");
    }

    const fn member(&mut self, name: &str) {
        self.quoted(name);
        self.put(b":");
    }

    const fn quoted(&mut self, text: &str) {
        assert!(
            is_one_line(text),
            "a shortcut's words are said and are one line"
        );
        self.put(b"\"");
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if matches!(bytes[i], b'"' | b'\\') {
                self.put(b"\\");
            }
            self.put(&[bytes[i]]);
            i += 1;
        }
        self.put(b"\"");
    }

    const fn put(&mut self, bytes: &[u8]) {
        if let Some(out) = &mut self.out {
            let mut i = 0;
            while i < bytes.len() {
                out[self.at + i] = bytes[i];
                i += 1;
            }
        }
        self.at += bytes.len();
    }
}

const fn is_said_before(shortcuts: &[Shortcut], at: usize) -> bool {
    let mut i = 0;
    while i < at {
        let same = match (shortcuts[i].id, shortcuts[at].id) {
            (Id::Act(one), Id::Act(another)) => one as u8 == another as u8,
            (Id::Own(one), Id::Own(another)) => is_same(one.as_bytes(), another.as_bytes()),
            _ => false,
        };
        if same {
            return true;
        }
        i += 1;
    }
    false
}

const fn is_same(one: &[u8], another: &[u8]) -> bool {
    if one.len() != another.len() {
        return false;
    }
    let mut i = 0;
    while i < one.len() {
        if one[i] != another[i] {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};

    use super::*;
    use crate::prelude::*;
    use crate::testing::TestAppContext;
    use crate::wire::keyboard::KeyState;
    use crate::wire::manifest;

    const PEN: Shortcut =
        Shortcut::new("tool/pen", Words::new("Pen, \"fine\"", "펜"), &["d", "\\"])
            .on_a_mac(&["shift-d"])
            .while_not_typing()
            .in_part("paper");
    const ERASE: Shortcut =
        Shortcut::new("erase", Words::as_is("Erase"), &["backspace"]).while_not_typing();
    const CLOSE: Shortcut = Shortcut::new("close", Words::as_is("Close the file"), &[]);

    #[derive(Default, Serialize, Deserialize)]
    struct Board {
        name: TextField,
        heard: Vec<String>,
    }
    impl Board {
        fn hear(
            says: &'static str,
        ) -> impl Fn(&mut Self, &KeyDownEvent, &mut Window, &mut Context<Self>) {
            move |board, _, _, cx| {
                board.heard.push(says.to_owned());
                cx.notify();
            }
        }
    }
    impl View for Board {
        const NAME: &'static str = "Board";
        const SHORTCUTS: &'static [Shortcut] = &[Shortcut::BOLD, Shortcut::FIND, PEN, ERASE, CLOSE];
    }
    impl Render for Board {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("board")
                .role(Role::Group)
                .aria_label(PEN.tip("Pen", cx))
                .aria_description(cx.tip("Undo", "secondary-z"))
                .capture_shortcut(Shortcut::FIND, cx.listener(Self::hear("find")))
                .on_shortcut(PEN, cx.listener(Self::hear("pen")))
                .on_shortcut(CLOSE, cx.listener(Self::hear("close")))
                .child(
                    div()
                        .id("paper")
                        .role(Role::Group)
                        .aria_label("Paper")
                        .focusable()
                        .on_own_shortcut(ERASE, cx.listener(Self::hear("erase")))
                        .child(Input::new("name", &self.name, "Name"))
                        .child(
                            div()
                                .id("ok")
                                .role(Role::Group)
                                .aria_label("OK")
                                .focusable(),
                        ),
                )
        }
    }

    fn heard(
        cx: &mut TestAppContext,
        board: &Entity<Board>,
        at: &str,
        keys: &[&str],
    ) -> Vec<String> {
        let before = board.read(|board| board.heard.len());
        cx.simulate_focus(at);
        for key in keys {
            cx.simulate_key_down(at, key);
        }
        board.read(|board| board.heard[before..].to_vec())
    }

    #[test]
    fn a_shortcut_is_heard_and_said_by_the_keys_the_person_gave_it() {
        let mut cx = TestAppContext::new();
        let board = cx.open::<Board>();
        assert_eq!(
            heard(&mut cx, &board, "paper", &["d", "p", "ctrl-f"]),
            ["pen", "find"]
        );
        assert_eq!(
            cx.interactivity("board").aria.label.as_deref(),
            Some("Pen (D)")
        );
        cx.simulate_shortcut(PEN, &["p"]);
        cx.simulate_shortcut(Shortcut::FIND, &[]);
        assert_eq!(
            heard(&mut cx, &board, "paper", &["d", "p", "ctrl-f"]),
            ["pen"]
        );
        assert_eq!(
            cx.interactivity("board").aria.label.as_deref(),
            Some("Pen (P)")
        );
        cx.simulate_shortcut(CLOSE, &["p"]);
        cx.simulate_shortcut(PEN, &[]);
        assert_eq!(heard(&mut cx, &board, "paper", &["p"]), ["close"]);
        assert_eq!(cx.interactivity("board").aria.label.as_deref(), Some("Pen"));
    }

    #[test]
    fn a_letter_typed_in_a_field_is_no_shortcut() {
        let mut cx = TestAppContext::new();
        let board = cx.open::<Board>();
        assert_eq!(heard(&mut cx, &board, "ok", &["d", "backspace"]), ["pen"]);
        let none: [&str; 0] = [];
        assert_eq!(heard(&mut cx, &board, "name", &["d", "backspace"]), none);
        assert_eq!(heard(&mut cx, &board, "name", &["ctrl-f"]), ["find"]);
        assert_eq!(heard(&mut cx, &board, "paper", &["backspace"]), ["erase"]);
    }

    #[test]
    fn a_mac_hears_and_says_keys_of_its_own() {
        let mut cx = TestAppContext::new();
        let board = cx.open::<Board>();
        let undo = |cx: &TestAppContext| cx.interactivity("board").aria.description.clone();
        assert_eq!(undo(&cx).as_deref(), Some("Undo (Ctrl Z)"));
        cx.simulate_command_keys(true);
        assert_eq!(undo(&cx).as_deref(), Some("Undo (⌘Z)"));
        assert_eq!(
            heard(&mut cx, &board, "paper", &["d", "shift-d", "cmd-f"]),
            ["pen", "find"]
        );
    }

    #[test]
    fn a_field_claims_the_keys_in_force() {
        let mut cx = TestAppContext::new();
        let board = cx.open::<Board>();
        let claims = |cx: &mut TestAppContext| {
            cx.update(&board, |_, _, cx| {
                let claims = Shortcut::BOLD.claims(cx);
                claims
                    .into_iter()
                    .map(|claim| (claim.key, claim.modifiers))
                    .collect::<Vec<_>>()
            })
        };
        let state = |key: &str| {
            let state = KeyState::from(&read(key, false).unwrap());
            (state.key, state.modifiers)
        };
        assert_eq!(claims(&mut cx), [state("ctrl-b")]);
        cx.simulate_shortcut(Shortcut::BOLD, &["ctrl-shift-b"]);
        assert_eq!(claims(&mut cx), [state("ctrl-shift-b")]);
    }

    #[test]
    fn the_manifests_line_reads_back_as_what_was_said() {
        const SAID: &[Shortcut] = Board::SHORTCUTS;
        let len = Line { out: None, at: 0 }.write(SAID);
        let mut line = vec![0; len];
        let written = Line {
            out: Some(&mut line),
            at: 0,
        };
        assert_eq!(written.write(SAID), len);
        let line = String::from_utf8(line).unwrap();
        let read = manifest::shortcuts(&format!("{}{line}", "\n".repeat(22)));
        let said: Vec<_> = SAID.iter().map(Shortcut::declared).collect();
        assert_eq!(read, said, "{line}");
        assert_eq!(Line { out: None, at: 7 }.write(&[]), 7);
    }
}
