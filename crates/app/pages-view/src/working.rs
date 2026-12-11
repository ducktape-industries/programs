//! Who works beside each block: harness's WorkingInParts for the open page read once, then what a
//! block of harness moved read alone at its part (WorkingOf), each agent's mark beside its block
//! saying what its turn is doing (WorkingTurns).
use std::collections::{BTreeMap, BTreeSet};

use harness::{PageRequest, Place, Working};
use pages::BlockId;
use view::methods::Change;
use view::prelude::*;
use working_view::Shown;

use crate::Pages;

impl Pages {
    fn working_resource(&self) -> Option<conversations::Resource> {
        let doc = self.doc.as_ref()?;
        Some(pages::discussed::resource(doc.page.id))
    }

    pub(crate) fn read_working(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.working,
            |view, cx| working_in(cx.host(), view.working_resource()),
            Self::read_working,
            Self::follow_turns,
        );
    }

    fn follow_turns(&mut self, cx: &mut Context<Self>) {
        let working: Vec<u64> = (self.working.ready().into_iter().flatten())
            .map(|work| work.conversation)
            .collect();
        working_view::follow(self, |view| &mut view.turns, working, cx);
    }

    pub(crate) fn harness_written(&mut self, change: &Change, cx: &mut Context<Self>) {
        let Some(resource) = self.working_resource() else {
            return;
        };
        let written = harness::working_in_parts_written(&change.keys, &resource);
        if written.bound {
            return self.read_working(cx);
        }
        let Some(held) = self.working.ready() else {
            return;
        };
        let turns_moved_unstood = !self.turns.stands()
            && (held.iter()).any(|work| written.own.contains(&work.conversation));
        let held_at = held
            .iter()
            .filter(|work| written.own.contains(&work.conversation))
            .filter_map(|work| Some((part_of(&work.place)?, work.conversation)));
        let mut parts: Vec<(conversations::Address, BTreeSet<u64>)> = Vec::new();
        for (at, conversation) in written.placed.into_iter().chain(held_at) {
            match parts.iter_mut().find(|(part, _)| *part == at) {
                Some((_, conversations)) => {
                    conversations.insert(conversation);
                }
                None => parts.push((at, BTreeSet::from([conversation]))),
            }
        }
        for (at, conversations) in parts {
            self.working_of(at, conversations, cx);
        }
        if turns_moved_unstood {
            working_view::read(self, |view| &mut view.turns, cx);
        }
    }

    fn working_of(
        &mut self,
        at: conversations::Address,
        conversations: BTreeSet<u64>,
        cx: &mut Context<Self>,
    ) {
        let asked = harness::ask::WorkingOf {
            at: at.clone(),
            conversations: conversations.iter().copied().collect(),
        };
        let read = cx.host().query(asked);
        cx.land(read, move |view: &mut Pages, read, cx| {
            let found = match read {
                Ok(found) => found,
                Err(refused) => {
                    return cx.log_refused("who works at a part a block moved", &refused);
                }
            };
            let Some(held) = view.working.ready_mut() else {
                return;
            };
            let was = held.clone();
            held.retain(|work| {
                let asked_here = part_of(&work.place).as_ref() == Some(&at);
                !(asked_here & conversations.contains(&work.conversation))
            });
            held.extend(found);
            if *held != was {
                cx.notify();
                view.follow_turns(cx);
            }
        })
        .detach();
    }

    pub(crate) fn working_marks(&self) -> BTreeMap<BlockId, Vec<Shown>> {
        let works = self.working.ready().map_or(&[][..], Vec::as_slice);
        let mut marks: BTreeMap<BlockId, Vec<Shown>> = BTreeMap::new();
        for work in works {
            let Some(block) = block_at(&work.place) else {
                continue;
            };
            let name =
                (self.names.get(&work.agent).cloned()).unwrap_or_else(|| work.agent.to_string());
            marks.entry(block).or_default().push(Shown::of(
                work,
                self.turns.of(work.conversation),
                name,
            ));
        }
        marks
    }
}

async fn working_in(
    host: Host,
    resource: Option<conversations::Resource>,
) -> Result<Vec<Working>, Error> {
    let Some(resource) = resource else {
        return Ok(Vec::new());
    };
    host.query_all(|after| harness::ask::WorkingInParts {
        resource: resource.clone(),
        page: PageRequest { after, limit: None },
    })
    .await
}

fn part_of(place: &Place) -> Option<conversations::Address> {
    let Place::Part { at, .. } = place else {
        return None;
    };
    Some(at.clone())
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
