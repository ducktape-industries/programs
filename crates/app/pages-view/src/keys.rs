//! The keys a block's field or a table's cell hears instead of the engine, and what each asks of the
//! page: Enter splits or goes a row down, Backspace at the start and Delete at the end join, Tab and
//! Shift+Tab move a list's line in and out, ↑ ↓ at the first and last row go on, paste and copy, and
//! the menu's own keys. What marks, links, saves and comments is a shortcut, on the keys the person gave it.
use view::wire::keyboard::{Key, KeyState, Named};
use view::wire::{Edge, KeyClaim, Mark};
use view::{App, Modifiers, Shortcut, Words};

use crate::block::{Kind, Shape};

pub(crate) const SHORTCUTS: &[Shortcut] = &[
    Shortcut::FIND,
    Shortcut::BOLD,
    Shortcut::ITALIC,
    Shortcut::CODE,
    LINK,
    COMMENT,
    SAVE,
];
const LINK: Shortcut =
    Shortcut::new("write/link", Words::new("Link", "링크"), &["secondary-k"]).while_typing();
pub(crate) const COMMENT: Shortcut = Shortcut::new(
    "comment",
    Words::new("Comment", "댓글"),
    &["secondary-shift-m"],
);
const SAVE: Shortcut =
    Shortcut::new("write/save", Words::new("Save", "저장"), &["secondary-s"]).while_typing();
const OF_THE_WORDS: [(Shortcut, Act); 6] = [
    (Shortcut::BOLD, Act::Mark(Mark::Strong)),
    (Shortcut::ITALIC, Act::Mark(Mark::Emphasis)),
    (Shortcut::CODE, Act::Mark(Mark::Code)),
    (LINK, Act::Link),
    (COMMENT, Act::Comment),
    (SAVE, Act::Save),
];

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

pub(crate) fn shortcuts(cx: &App) -> Vec<KeyClaim> {
    let claims = |(shortcut, _): (Shortcut, Act)| shortcut.claims(cx);
    OF_THE_WORDS.into_iter().flat_map(claims).collect()
}

pub(crate) fn asked_by(key: &KeyState, cx: &App) -> Option<Act> {
    let mut asked = OF_THE_WORDS.into_iter();
    let asked = asked.find(|(shortcut, _)| shortcut.is_claimed(key, cx));
    asked.map(|(_, act)| act)
}

fn past_the_words() -> [(Edge, KeyClaim); 2] {
    [
        (Edge::FirstRow, bare(Named::ArrowUp)),
        (Edge::LastRow, bare(Named::ArrowDown)),
    ]
}

pub(crate) fn cell_claims() -> ([KeyClaim; 2], [(Edge, KeyClaim); 3]) {
    let [above, below] = past_the_words();
    let back = (Edge::Start, bare(Named::Backspace));
    (
        [bare(Named::Escape), bare(Named::Enter)],
        [above, below, back],
    )
}

pub(crate) fn claims(
    kind: &Kind,
    menu: MenuKeys,
    host_gives_up_tab: bool,
) -> (Vec<KeyClaim>, Vec<(Edge, KeyClaim)>) {
    let mut anywhere = vec![chord("v"), chord("c"), bare(Named::Escape)];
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
            "v" => Some(Act::Paste),
            "c" => Some(Act::Copy),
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

pub(crate) const KINDS: [(Words, &str, Make); 14] = [
    (Words::new("Text", "텍스트"), "pilcrow", || {
        Kind::Paragraph
    }),
    (Words::new("Heading 1", "제목 1"), "heading-1", || {
        Kind::Heading(1)
    }),
    (Words::new("Heading 2", "제목 2"), "heading-2", || {
        Kind::Heading(2)
    }),
    (Words::new("Heading 3", "제목 3"), "heading-3", || {
        Kind::Heading(3)
    }),
    (
        Words::new("Bulleted list", "글머리 기호 목록"),
        "list",
        || Kind::Bullet { indent: 0 },
    ),
    (
        Words::new("Numbered list", "번호 목록"),
        "list-ordered",
        || Kind::Numbered {
            indent: 0,
            number: 1,
        },
    ),
    (Words::new("To-do", "할 일"), "square-check", || {
        Kind::Todo { indent: 0 }
    }),
    (Words::new("Image", "이미지"), "image", || Kind::Image {
        url: String::new(),
    }),
    (Words::new("Toggle", "토글"), "chevron-right", || {
        Kind::Toggle { open: false }
    }),
    (Words::new("Quote", "인용"), "quote", || Kind::Quote),
    (Words::new("Callout", "콜아웃"), "info", || {
        Kind::Callout("NOTE".into())
    }),
    (Words::new("Code", "코드"), "code", || Kind::Code {
        lang: String::new(),
    }),
    (Words::new("Divider", "구분선"), "minus", || {
        Kind::Divider
    }),
    (Words::new("Table", "표"), "table", || Kind::Table {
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
