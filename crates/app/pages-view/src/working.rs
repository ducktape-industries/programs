//! Who works for each block (harness MarksInParts), each agent's mark saying what its turn is
//! doing (TurnsNow). `ui/at_work.rs` draws them right of the block's words.
use std::collections::BTreeMap;

use harness_contract::{Mark, Place};
use pages_contract::BlockId;
use view::prelude::*;
use working_view::{Doing, Shown};

use crate::Pages;
use crate::page_lines::{Beside, beside};

impl Pages {
    fn working_resource(&self) -> Option<conversations_contract::Resource> {
        let doc = self.doc.as_ref()?;
        Some(pages_contract::discussed::resource(doc.page.id))
    }

    pub(crate) fn read_working(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.open_page.working,
            |view, reading| working_in(reading.host(), view.working_resource()),
            Self::read_working,
            Self::follow_turns,
        );
    }

    pub(crate) fn follow_turns(&mut self, cx: &mut Context<Self>) {
        let working: Vec<u64> = (self.open_page.working.ready().into_iter().flatten())
            .map(|work| work.conversation)
            .collect();
        working_view::follow(
            self,
            |view| &mut view.open_page.turns,
            Self::doings,
            working,
            cx,
        );
    }

    fn doings(&self) -> Vec<Doing> {
        (self.open_page.working.ready().into_iter().flatten())
            .map(|work| self.open_page.turns.doing(work.conversation, &work.state))
            .collect()
    }

    pub(crate) fn work_link(&self, agent: u64, conversation: u64) -> Option<String> {
        working_view::work_link(&self.chain, agent, conversation)
    }

    pub(crate) fn open_work(&self, agent: u64, conversation: u64, cx: &mut Context<Self>) {
        match self.work_link(agent, conversation) {
            Some(link) => cx.host().open_link_beside(&link),
            None => cx.host().log("no link to open: the session names no chain"),
        }
    }

    pub(crate) fn working_marks(&self, cx: &App) -> BTreeMap<Beside, Vec<Shown>> {
        let mut marks: BTreeMap<Beside, Vec<Shown>> = BTreeMap::new();
        let Some(doc) = &self.doc else { return marks };
        let works = self
            .open_page
            .working
            .ready()
            .map_or(&[][..], Vec::as_slice);
        for work in works {
            let place = block_at(&work.place).and_then(|block| beside(doc.around(block), block));
            let Some(at) = place else { continue };
            let name = self.name_of(work.agent);
            let shown = Shown::of(work, &self.open_page.turns, name, cx);
            marks.entry(at).or_default().push(shown);
        }
        marks
    }
}

async fn working_in(
    host: Host,
    resource: Option<conversations_contract::Resource>,
) -> Result<Vec<Mark>, Error> {
    let Some(resource) = resource else {
        return Ok(Vec::new());
    };
    host.query_all(|page| harness_contract::ask::MarksInParts {
        resource: resource.clone(),
        page,
    })
    .await
}

fn block_at(place: &Place) -> Option<BlockId> {
    let Place::Part { at, .. } = place else {
        return None;
    };
    match at.anchor.as_slice() {
        [part] if part.kind == pages_contract::discussed::BLOCK => part.id.parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(place: Place) -> Option<BlockId> {
        block_at(&place)
    }

    #[test]
    fn a_work_stands_at_the_block_its_part_names_and_nowhere_else() {
        let block = pages::discussed::block_address(1, 5);
        assert_eq!(
            at(Place::Part {
                at: block.clone(),
                root: Some(3)
            }),
            Some(5)
        );
        let page = pages::discussed::resource(1);
        assert_eq!(
            at(Place::Resource {
                resource: page.clone(),
                root: None
            }),
            None
        );
        let cell = conversations::Address::at(page, vec![conversations::Part::new("cell", "5")]);
        assert_eq!(
            at(Place::Part {
                at: cell,
                root: None
            }),
            None
        );
    }
}
