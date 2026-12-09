//! Who works beside each block: harness's WorkingInParts for the open page, one standing question,
//! each agent's mark beside the block whose part its turn works at.
use std::collections::BTreeMap;

use harness::{PageRequest, PageResponse, Place, Working};
use pages::BlockId;
use view::prelude::*;
use working_view::Shown;

use crate::Pages;

#[derive(Clone, Debug)]
pub(crate) struct Work(pub(crate) PageResponse<Working>);

impl PartialEq for Work {
    fn eq(&self, other: &Self) -> bool {
        self.0.items == other.0.items && self.0.next == other.0.next
    }
}

impl Pages {
    fn working_ask(&self) -> Option<harness::ask::WorkingInParts> {
        let doc = self.doc.as_ref()?;
        Some(harness::ask::WorkingInParts {
            resource: pages::discussed::resource(doc.page.id),
            page: PageRequest::first(doc.rows.len().max(1) as u64),
        })
    }

    pub(crate) fn read_working(&mut self, cx: &mut Context<Self>) {
        let Some(question) = self.working_ask() else {
            return;
        };
        cx.live(
            self,
            |view| &mut view.working,
            question,
            |page| Some(Work(page)),
            |view, cx| view.read_working_whole(cx),
        );
    }

    fn read_working_whole(&mut self, cx: &mut Context<Self>) {
        let Some(question) = self.working_ask() else {
            return;
        };
        cx.reread(
            self,
            |view| &mut *view.working,
            move |_, cx| {
                let read = cx.host().query(question);
                async move { read.await.map(Work) }
            },
            |view, cx| view.read_working_whole(cx),
        );
    }

    pub(crate) fn working_marks(&self) -> BTreeMap<BlockId, Vec<Shown>> {
        let works = self.working.ready().map_or(&[][..], |work| &work.0.items);
        let mut marks: BTreeMap<BlockId, Vec<Shown>> = BTreeMap::new();
        for work in works {
            let Some(block) = block_at(&work.place) else {
                continue;
            };
            let name =
                (self.names.get(&work.agent).cloned()).unwrap_or_else(|| work.agent.to_string());
            marks
                .entry(block)
                .or_default()
                .push(Shown::of(work, name, None));
        }
        marks
    }
}

fn block_at(place: &Place) -> Option<BlockId> {
    let Place::Part { at, .. } = place else {
        return None;
    };
    match at.anchor.as_slice() {
        [part] if part.kind == pages::discussed::BLOCK => part.id.parse().ok(),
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
    fn a_work_stands_beside_the_block_its_part_names_and_nowhere_else() {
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
