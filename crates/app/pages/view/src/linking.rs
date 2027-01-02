//! The address of a link on the open page: the field it is typed in, where typed words lead, and
//! the link set, changed or taken off the words in hand.
use pages_contract::{BlockId, markdown};
use view::prelude::*;
use view::wire::TextRange;

use crate::Pages;
use crate::find::Place;

pub(crate) const FIELD: &str = "pages-link-address";

/// An address being typed for words of `row`, which `stands` says lead somewhere already.
pub(crate) struct Linking {
    pub(crate) row: BlockId,
    pub(crate) address: TextField,
    pub(crate) stands: bool,
}

impl Linking {
    pub(crate) fn leads(&self) -> Option<String> {
        leads(&self.address.text())
    }
}

fn names_its_way(words: &str) -> bool {
    words.contains("://") | words.starts_with('/') | markdown::mail(words).is_some()
}

pub(crate) fn leads(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let is_part = typed.is_empty() | typed.ends_with("://") | typed.contains(char::is_whitespace);
    (!is_part).then(|| match names_its_way(typed) {
        true => markdown::address(typed),
        false => format!("https://{typed}"),
    })
}

impl Pages {
    pub(crate) fn link_at_caret(&self) -> Option<(Place, String)> {
        let open = &self.open_page;
        let at = open.focus.at_words()?;
        if self.only_shows() | open.menu.is_some() | open.linking.is_some() {
            return None;
        }
        Some((at, self.doc.as_ref()?.link_at(at)?))
    }

    pub(crate) fn words_being_linked(&self, row: BlockId) -> Option<TextRange> {
        let open = self.open_page.linking.as_ref()?;
        let doc = self.doc.as_ref().filter(|_| open.row == row)?;
        doc.words_to_link(row).map(|(words, _)| words.into())
    }

    pub(crate) fn link_words(&mut self, row: BlockId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let Some((words, stands)) = doc.words_to_link(row) else {
            return;
        };
        self.open_page.menu = None;
        let inline = doc.row(row).map(|row| &row.block.inline);
        let marked = stands.filter(|to| inline.is_some_and(|inline| inline.is_marked_to(to)));
        let words = inline.and_then(|inline| inline.text.get(words));
        let own = words.filter(|words| marked.is_none() & names_its_way(words.trim()));
        if let Some(leads) = own.and_then(leads) {
            return self.set_link(row, Some(leads), window, cx);
        }
        self.open_page.linking = Some(Linking {
            row,
            stands: marked.is_some(),
            address: TextField::new(marked.unwrap_or_default()),
        });
        self.focus_off(FIELD, window);
        cx.notify();
    }

    pub(crate) fn set_link(
        &mut self,
        row: BlockId,
        leads: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_page.linking = None;
        let linked = self.doc.as_mut().is_some_and(|doc| doc.link(row, leads));
        if linked {
            self.edited(cx);
        }
        self.focus_row(row, window);
        cx.notify();
    }

    pub(crate) fn submit_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed =
            (self.open_page.linking.as_ref()).and_then(|open| Some((open.row, open.leads()?)));
        if let Some((row, leads)) = typed {
            self.set_link(row, Some(leads), window, cx);
        }
    }

    pub(crate) fn close_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.open_page.linking.take() {
            self.focus_row(open.row, window);
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_address_leads_where_it_says_and_a_bare_name_is_a_site() {
        let to = |typed: &str| leads(typed);
        assert_eq!(
            to(" ducktape.run ").as_deref(),
            Some("https://ducktape.run")
        );
        assert_eq!(to("http://a.b/c").as_deref(), Some("http://a.b/c"));
        assert_eq!(to("/shared/plan.md").as_deref(), Some("/shared/plan.md"));
        for mail in ["hong@byeongsu.dev", "mailto:hong@byeongsu.dev"] {
            assert_eq!(to(mail).as_deref(), Some("mailto:hong@byeongsu.dev"));
        }
        assert_eq!((to(""), to("https://"), to("the plan")), (None, None, None));
    }
}
