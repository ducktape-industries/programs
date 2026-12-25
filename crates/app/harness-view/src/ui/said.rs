//! What somebody said, as it is drawn: on one line or whole, with whom it mentions and what it links
//! by name. Whole, it takes the size its place gives it.
use std::collections::BTreeMap;
use std::rc::Rc;

use conversations_contract::document::{self, Mentions};
use conversations_contract::message::{Block, Mark, every_block};
use fence_view::Fences;
use view::accounts::Names;
use view::design::{Ladder, Type, space};
use view::labels::Labels;
use view::prelude::*;
use view::{Div, Stateful, Window};

use crate::spoken::Words;

#[derive(Clone, PartialEq)]
pub(crate) struct Text {
    words: Words,
    people: Vec<String>,
    links: BTreeMap<String, String>,
}

impl Text {
    pub(crate) fn of(words: &Words, labels: &Labels, names: &Names) -> Text {
        let spans = every_block(&words.blocks).flat_map(Block::spans);
        let people = spans
            .flat_map(|span| &span.marks)
            .filter_map(|mark| match mark {
                Mark::Mention(who) => Some(names.member(who)),
                _ => None,
            });
        let links = words.bare.iter();
        let links = links.map(|link| (link.clone(), labels.shown(link)));
        Text {
            people: people.collect(),
            links: links.collect(),
            words: words.clone(),
        }
    }

    fn document(&self, names: &Names) -> Vec<markdown::Block> {
        let said = document::read(&self.words.blocks, names, Mentions::NameOnly);
        markdown::labels::labelled(&said, &|link| self.links.get(link).cloned())
    }

    pub(crate) fn line(&self, names: &Names) -> String {
        document::on_one_line(&self.document(names))
    }

    pub(super) fn whole(
        &self,
        id: impl Into<String>,
        size: Type,
        (names, fences): (&Names, &Fences),
        cx: &mut App,
        theme: &Theme,
        ladder: &Ladder,
    ) -> Stateful<Div> {
        let id = id.into();
        let document = self.document(names);
        let on_link: markdown::OnLink =
            Rc::new(|link: &String, _: &mut Window, cx: &mut App| cx.host().open_link(link));
        let mut fence = fences.in_document(id.clone(), &id, ladder, theme, cx);
        let said = div()
            .id(SharedString::from(id.clone()))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::SM)
            .text_type(size);
        if ladder.touch {
            let sized = Ladder {
                body: size,
                ..*ladder
            };
            return said.child(markdown::phone::markdown(
                &id, &document, &on_link, &mut fence, &sized, theme,
            ));
        }
        document.iter().enumerate().fold(said, |said, (at, block)| {
            let key = format!("{id}-{at}");
            said.child(markdown::desktop::block(
                &key, block, theme, &on_link, &mut fence,
            ))
        })
    }
}
