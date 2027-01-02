use super::*;
use view::StyleRefinement;

fn roster_of(count: usize) -> Vec<MentionChoice> {
    (0..count)
        .map(|n| MentionChoice {
            token: format!("<@{n}>"),
            label: format!("user{n:04}"),
            hint: None,
            picture: None,
            offered: true,
            sigil: '@',
            typed: false,
            group: None,
            network: None,
            logo: None,
        })
        .collect()
}

fn style_of(root: &wire::Node, styles: &wire::Styles, key: &str) -> StyleRefinement {
    let found = node(root, key).unwrap_or_else(|| panic!("{key} is not drawn"));
    styles[found.style().expect("a styled node")].clone()
}

#[test]
fn many_accounts_scroll_inside_twelve_rows_above_the_composer() {
    let choices = roster_of(2_000);
    let (root, styles) = lowered_styled(&caret("@", 1), "c", &choices);
    let frame = style_of(&root, &styles, "c/mention-menu");
    assert_eq!(frame.inset.bottom, Some(view::relative(1.).into()));
    assert_eq!(frame.inset.left, Some(px(0.).into()));
    assert_eq!(frame.inset.right, Some(px(0.).into()));
    let list = style_of(&root, &styles, "c/mentions");
    let most = view::Rems(design::size::ROW.0 * mention_view::MENU_ROWS);
    assert_eq!(list.size.height, Some(most.into()));
    let Some(wire::Node::UniformList {
        count, children, ..
    }) = node(&root, "c/mentions")
    else {
        panic!("the matches are a list")
    };
    assert_eq!(*count, choices.len(), "no match is left out");
    assert!(
        children.len() < choices.len(),
        "only the rows around what shows are drawn: {}",
        children.len()
    );
}

#[test]
fn a_few_matches_take_only_their_rows() {
    let (root, styles) = lowered_styled(&caret("@", 1), "c", &roster_of(3));
    let list = style_of(&root, &styles, "c/mentions");
    let three = view::Rems(design::size::ROW.0 * 3.);
    assert_eq!(list.size.height, Some(three.into()));
}

#[test]
fn the_arrows_reach_the_last_match_and_bring_it_into_view() {
    let choices = roster_of(300);
    let last = choices.len() - 1;
    let mut draft = caret("@", 1);
    let press = |draft: &mut Draft, keystroke: &'static str| {
        let tag = draft
            .key_tag(&key(keystroke), false, &choices, false)
            .expect("the open menu claims the arrows");
        draft.act(&tag, "c/editor", &choices);
    };
    for _ in 0..=last {
        press(&mut draft, "down");
    }
    assert_eq!(
        draft.highlight.picked(choices.len()),
        Some(last),
        "past the last, down stays there"
    );
    let selected = |draft: &Draft, index: usize| {
        let (root, _) = lowered_styled(draft, "c", &choices);
        let key = format!("c/mention/<@{index}>");
        let Some(wire::Node::Container(wire::ContainerNode {
            interactivity: Some(interactivity),
            ..
        })) = node(&root, &key)
        else {
            panic!("{key} is not drawn")
        };
        interactivity.aria.selected
    };
    assert_eq!(selected(&draft, last), Some(true));
    press(&mut draft, "up");
    assert_eq!(draft.highlight.picked(choices.len()), Some(last - 1));
    assert_eq!(selected(&draft, last - 1), Some(true));
}
