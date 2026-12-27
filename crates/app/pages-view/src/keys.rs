//! The keys a block's field or a table's cell hears instead of the engine, and what each asks of the
//! page: Enter splits or goes a row down, Backspace at the start and Delete at the end join, Tab and
//! Shift+Tab move a list's line in and out, ↑ ↓ at the first and last row go on, the chords mark,
//! link, save, paste and copy, and the menu's own keys.
use view::Modifiers;
use view::wire::keyboard::{Key, KeyState, Named};
use view::wire::{Edge, KeyClaim, Mark};

use crate::block::{Kind, Shape};

/// What a block's open menu takes of its keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuKeys {
    /// No menu is open on the block: every key is the block's.
    Shut,
    /// A menu is open with nothing to pick: Escape is the menu's, the rest the block's.
    Empty,
    /// A menu is open with rows to pick: the arrows, Enter and Escape are the menu's.
    Choosing,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    Split,
    JoinBack,
    JoinForward,
    Indent,
    Outdent,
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

pub(crate) fn bare(key: Named) -> KeyClaim {
    KeyClaim {
        key: Key::Named(key),
        modifiers: Modifiers::default(),
        command: false,
    }
}

fn shifted(key: Named) -> KeyClaim {
    KeyClaim {
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        ..bare(key)
    }
}

fn chord(key: &str) -> KeyClaim {
    KeyClaim {
        key: Key::Character(key.into()),
        modifiers: Modifiers::default(),
        command: true,
    }
}

fn comment() -> KeyClaim {
    KeyClaim {
        key: Key::Character("m".into()),
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        command: true,
    }
}

const OF_THE_BLOCK: [fn() -> KeyClaim; 2] = [comment, || bare(Named::Escape)];

fn past_the_words() -> [(Edge, KeyClaim); 2] {
    [
        (Edge::FirstRow, bare(Named::ArrowUp)),
        (Edge::LastRow, bare(Named::ArrowDown)),
    ]
}

pub(crate) fn cell_claims() -> ([KeyClaim; 3], [(Edge, KeyClaim); 3]) {
    let [comment, escape] = OF_THE_BLOCK.map(|claim| claim());
    let [above, below] = past_the_words();
    let back = (Edge::Start, bare(Named::Backspace));
    ([comment, escape, bare(Named::Enter)], [above, below, back])
}

const CHORDS: [&str; 7] = ["b", "i", "e", "k", "s", "v", "c"];

pub(crate) fn claims(
    kind: &Kind,
    menu: MenuKeys,
    host_gives_up_tab: bool,
) -> (Vec<KeyClaim>, Vec<(Edge, KeyClaim)>) {
    let mut anywhere: Vec<KeyClaim> = CHORDS.iter().map(|key| chord(key)).collect();
    anywhere.extend(OF_THE_BLOCK.map(|claim| claim()));
    let code = matches!(kind, Kind::Code { .. } | Kind::Raw);
    if !code {
        anywhere.push(bare(Named::Enter));
    }
    if kind.is_list() & host_gives_up_tab {
        anywhere.extend([bare(Named::Tab), shifted(Named::Tab)]);
    }
    let mut edges = vec![
        (Edge::Start, bare(Named::Backspace)),
        (Edge::End, bare(Named::Delete)),
    ];
    match menu {
        MenuKeys::Choosing => {
            for claim in [Named::ArrowUp, Named::ArrowDown, Named::Enter].map(bare) {
                let claimed = anywhere.contains(&claim);
                if !claimed {
                    anywhere.push(claim);
                }
            }
        }
        MenuKeys::Shut | MenuKeys::Empty => edges.extend(past_the_words()),
    }
    (anywhere, edges)
}

pub(crate) fn act(key: &KeyState, menu: MenuKeys) -> Option<Act> {
    let command = key.modifiers.control | key.modifiers.platform;
    let plain = !command & !key.modifiers.shift & !key.modifiers.alt;
    let with_shift = !command & key.modifiers.shift & !key.modifiers.alt;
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
    if let (Named::Tab, true) = (named, with_shift) {
        return Some(Act::Outdent);
    }
    match (named, menu, plain) {
        (Named::ArrowUp, MenuKeys::Choosing, true) => Some(Act::MenuUp),
        (Named::ArrowDown, MenuKeys::Choosing, true) => Some(Act::MenuDown),
        (Named::Enter, MenuKeys::Choosing, true) => Some(Act::MenuPick),
        (Named::Escape, MenuKeys::Shut, _) => Some(Act::Escape),
        (Named::Escape, _, _) => Some(Act::MenuClose),
        (Named::Enter, _, true) => Some(Act::Split),
        (Named::Backspace, _, true) => Some(Act::JoinBack),
        (Named::Delete, _, true) => Some(Act::JoinForward),
        (Named::Tab, _, true) => Some(Act::Indent),
        (Named::ArrowUp, _, true) => Some(Act::Up),
        (Named::ArrowDown, _, true) => Some(Act::Down),
        _ => None,
    }
}

type Make = fn() -> Kind;

pub(crate) const KINDS: [(&str, &str, Make); 14] = [
    ("Text", "pilcrow", || Kind::Paragraph),
    ("Heading 1", "heading-1", || Kind::Heading(1)),
    ("Heading 2", "heading-2", || Kind::Heading(2)),
    ("Heading 3", "heading-3", || Kind::Heading(3)),
    ("Bulleted list", "list", || Kind::Bullet { indent: 0 }),
    ("Numbered list", "list-ordered", || Kind::Numbered {
        indent: 0,
        number: 1,
    }),
    ("To-do", "square-check", || Kind::Todo { indent: 0 }),
    ("Image", "image", || Kind::Image { url: String::new() }),
    ("Toggle", "chevron-right", || Kind::Toggle { open: false }),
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
        use MenuKeys::{Choosing, Shut};
        assert_eq!(act(&state("enter"), Shut), Some(Act::Split));
        assert_eq!(act(&state("enter"), Choosing), Some(Act::MenuPick));
        assert_eq!(act(&state("backspace"), Shut), Some(Act::JoinBack));
        assert_eq!(act(&state("up"), Shut), Some(Act::Up));
        assert_eq!(act(&state("up"), Choosing), Some(Act::MenuUp));
        assert_eq!(act(&state("down"), Choosing), Some(Act::MenuDown));
        assert_eq!(act(&state("escape"), Choosing), Some(Act::MenuClose));
        assert_eq!(act(&state("escape"), Shut), Some(Act::Escape));
        assert_eq!(act(&state("cmd-b"), Shut), Some(Act::Mark(Mark::Strong)));
        assert_eq!(act(&state("shift-enter"), Shut), None);
        assert_eq!(act(&state("tab"), Shut), Some(Act::Indent));
        assert_eq!(act(&state("shift-tab"), Shut), Some(Act::Outdent));
    }

    #[test]
    fn a_menu_with_nothing_to_pick_keeps_only_escape() {
        use MenuKeys::{Choosing, Empty};
        assert_eq!(act(&state("enter"), Empty), Some(Act::Split));
        assert_eq!(act(&state("up"), Empty), Some(Act::Up));
        assert_eq!(act(&state("down"), Empty), Some(Act::Down));
        assert_eq!(act(&state("escape"), Empty), Some(Act::MenuClose));
        let (anywhere, edges) = claims(&Kind::Paragraph, Empty, true);
        assert!(!anywhere.contains(&bare(Named::ArrowDown)));
        assert!(edges.contains(&(Edge::LastRow, bare(Named::ArrowDown))));
        let (anywhere, edges) = claims(&Kind::Paragraph, Choosing, true);
        let enters = anywhere
            .iter()
            .filter(|claim| **claim == bare(Named::Enter));
        assert_eq!(enters.count(), 1);
        assert!(anywhere.contains(&bare(Named::ArrowDown)));
        assert!(
            !edges
                .iter()
                .any(|(_, claim)| *claim == bare(Named::ArrowDown))
        );
    }

    #[test]
    fn the_engine_keeps_its_keys_but_at_the_edges() {
        let (anywhere, edges) = claims(&Kind::Bullet { indent: 0 }, MenuKeys::Shut, true);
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
            MenuKeys::Shut,
            true,
        );
        assert!(!code.contains(&bare(Named::Enter)));
        assert!(!code.contains(&bare(Named::Tab)));
    }

    #[test]
    fn a_line_of_a_list_takes_tab_from_a_host_that_gives_it_up() {
        for indent in [0, 1] {
            for kind in [Kind::Bullet { indent }, Kind::Todo { indent }] {
                for gives_up in [true, false] {
                    let (anywhere, _) = claims(&kind, MenuKeys::Shut, gives_up);
                    for tab in [bare(Named::Tab), shifted(Named::Tab)] {
                        assert_eq!(anywhere.contains(&tab), gives_up, "{kind:?}");
                    }
                }
            }
        }
    }
}
