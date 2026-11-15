//! The keys a block's field hears instead of the engine, and what each asks of the page: Enter
//! splits, Backspace at the start and Delete at the end join, ↑ ↓ on the first and last row move
//! between blocks, the chords mark, link, save, paste and copy, and the menu's own keys.
use view::Modifiers;
use view::wire::keyboard::{Key, KeyState, Named};
use view::wire::{Edge, KeyClaim, Mark};

use crate::md::Kind;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    Split,
    JoinBack,
    JoinForward,
    Up,
    Down,
    Mark(Mark),
    Link,
    Save,
    Paste,
    Copy,
    Comment,
    Escape,
    MenuUp,
    MenuDown,
    MenuPick,
    MenuClose,
}

fn bare(key: Named) -> KeyClaim {
    KeyClaim {
        key: Key::Named(key),
        modifiers: Modifiers::default(),
        command: false,
    }
}

fn chord(key: &str) -> KeyClaim {
    KeyClaim {
        key: Key::Character(key.into()),
        modifiers: Modifiers::default(),
        command: true,
    }
}

const CHORDS: [&str; 7] = ["b", "i", "e", "k", "s", "v", "c"];

pub(crate) fn claims(kind: &Kind, menu_open: bool) -> (Vec<KeyClaim>, Vec<(Edge, KeyClaim)>) {
    let mut anywhere: Vec<KeyClaim> = CHORDS.iter().map(|key| chord(key)).collect();
    anywhere.push(KeyClaim {
        key: Key::Character("m".into()),
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        command: true,
    });
    anywhere.push(bare(Named::Escape));
    let code = matches!(kind, Kind::Code { .. } | Kind::Raw);
    if !code {
        anywhere.push(bare(Named::Enter));
    }
    let mut edges = vec![
        (Edge::Start, bare(Named::Backspace)),
        (Edge::End, bare(Named::Delete)),
    ];
    match menu_open {
        true => {
            anywhere.extend([Named::ArrowUp, Named::ArrowDown, Named::Enter].map(bare));
            anywhere.dedup();
        }
        false => edges.extend([
            (Edge::FirstRow, bare(Named::ArrowUp)),
            (Edge::LastRow, bare(Named::ArrowDown)),
        ]),
    }
    (anywhere, edges)
}

pub(crate) fn act(key: &KeyState, menu_open: bool) -> Option<Act> {
    let command = key.modifiers.control | key.modifiers.platform;
    let plain = !command & !key.modifiers.shift & !key.modifiers.alt;
    if command {
        let Key::Character(character) = &key.key else {
            return None;
        };
        return match character.to_ascii_lowercase().as_str() {
            "b" => Some(Act::Mark(Mark::Strong)),
            "i" => Some(Act::Mark(Mark::Emphasis)),
            "e" => Some(Act::Mark(Mark::Code)),
            "k" => Some(Act::Link),
            "s" => Some(Act::Save),
            "v" => Some(Act::Paste),
            "c" => Some(Act::Copy),
            "m" if key.modifiers.shift => Some(Act::Comment),
            _ => None,
        };
    }
    let Key::Named(named) = &key.key else {
        return None;
    };
    match (named, menu_open, plain) {
        (Named::ArrowUp, true, true) => Some(Act::MenuUp),
        (Named::ArrowDown, true, true) => Some(Act::MenuDown),
        (Named::Enter, true, true) => Some(Act::MenuPick),
        (Named::Escape, true, _) => Some(Act::MenuClose),
        (Named::Escape, false, _) => Some(Act::Escape),
        (Named::Enter, false, true) => Some(Act::Split),
        (Named::Backspace, _, true) => Some(Act::JoinBack),
        (Named::Delete, _, true) => Some(Act::JoinForward),
        (Named::ArrowUp, false, true) => Some(Act::Up),
        (Named::ArrowDown, false, true) => Some(Act::Down),
        _ => None,
    }
}

type Make = fn() -> Kind;

pub(crate) const KINDS: [(&str, &str, Make); 13] = [
    ("Text", "pilcrow", || Kind::Paragraph),
    ("Heading 1", "heading-1", || Kind::Heading(1)),
    ("Heading 2", "heading-2", || Kind::Heading(2)),
    ("Heading 3", "heading-3", || Kind::Heading(3)),
    ("Bulleted list", "list", || Kind::Bullet { indent: 0 }),
    ("Numbered list", "list-ordered", || Kind::Numbered {
        indent: 0,
        number: 1,
    }),
    ("To-do", "square-check", || Kind::Todo {
        indent: 0,
        done: false,
    }),
    ("Toggle", "chevron-right", || Kind::Toggle { open: true }),
    ("Quote", "quote", || Kind::Quote),
    ("Callout", "info", || Kind::Callout("NOTE".into())),
    ("Code", "code", || Kind::Code {
        lang: String::new(),
    }),
    ("Divider", "minus", || Kind::Divider),
    ("Table", "table", || Kind::Table {
        aligns: vec!["---".into(); 2],
    }),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn state(keys: &'static str) -> KeyState {
        KeyState::from(&view::Keystroke::parse(keys).expect("a keystroke"))
    }

    #[test]
    fn the_keys_ask_what_notion_does() {
        assert_eq!(act(&state("enter"), false), Some(Act::Split));
        assert_eq!(act(&state("enter"), true), Some(Act::MenuPick));
        assert_eq!(act(&state("backspace"), false), Some(Act::JoinBack));
        assert_eq!(act(&state("up"), false), Some(Act::Up));
        assert_eq!(act(&state("up"), true), Some(Act::MenuUp));
        assert_eq!(act(&state("cmd-b"), false), Some(Act::Mark(Mark::Strong)));
        assert_eq!(act(&state("shift-enter"), false), None);
    }

    #[test]
    fn the_engine_keeps_its_keys_but_at_the_edges() {
        let (anywhere, edges) = claims(&Kind::Paragraph, false);
        assert!(anywhere.iter().all(|claim| !claim.engine_owned()));
        let edge_claims: Vec<_> = edges
            .into_iter()
            .map(|(edge, claim)| view::wire::EdgeClaim { claim, edge })
            .collect();
        assert!(view::wire::validate_edge_claims(&edge_claims).is_ok());
        let (code, _) = claims(
            &Kind::Code {
                lang: String::new(),
            },
            false,
        );
        assert!(!code.contains(&bare(Named::Enter)));
    }
}
