//! Whether words are drawn in a colour that can be read: `faint` is for a mark and for what takes no press,
//! and words are `muted` at the quietest (`crates/sdk/design/README.md`, "What a look keeps readable").
use super::texts;
use crate::Hsla;
use crate::wire::{Node, Styles};

struct Seen<'a> {
    styles: &'a Styles,
    faint: Hsla,
    unread: Vec<String>,
}

pub(crate) fn assert_words_seen(tree: &Node, styles: &Styles, faint: Hsla) {
    let mut seen = Seen {
        styles,
        faint,
        unread: Vec::new(),
    };
    seen.walk(tree, None);
    let unread = seen.unread;
    assert!(
        unread.is_empty(),
        "words are drawn `faint`, which a person with weak sight cannot read; `muted` is the quietest a \
         word may be (crates/sdk/design/README.md, \"What a look keeps readable\"): {unread:#?}"
    );
}

impl Seen<'_> {
    fn walk(&mut self, node: &Node, above: Option<Hsla>) {
        let own = node.style().and_then(|style| self.styles[style].text.color);
        let is_no_press = match own == Some(self.faint) {
            true => holds_no_press(node),
            false => takes_no_press(node),
        };
        if is_no_press {
            return;
        }
        let ink = own.or(above);
        let is_words = matches!(node, Node::Text(_) | Node::RichText { .. });
        if is_words & (ink == Some(self.faint)) {
            let words = texts(Some(node)).into_iter();
            let words = words.filter(|words| words.contains(char::is_alphanumeric));
            self.unread.extend(words);
        }
        for child in node.children() {
            self.walk(child, ink);
        }
    }
}

fn takes_no_press(node: &Node) -> bool {
    (node.interactivity()).is_some_and(|said| said.aria.disabled == Some(true))
}

fn holds_no_press(node: &Node) -> bool {
    takes_no_press(node) | node.children().iter().any(holds_no_press)
}
