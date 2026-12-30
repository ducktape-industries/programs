//! What agents say to one another in a conversation told with its words alone (`Given::said_alone`): which messages those
//! are, and whose talk a run of them is. One that opens by naming an agent is put to that agent. One that opens with its
//! own words is there for whoever follows the work, where the agent whose work it is wrote it (`Rows::told_by`); another's
//! is said to that agent, unless a person may be waiting on its author, whomever else it asks for help meanwhile.
use std::collections::BTreeMap;

use abi::open::Open;
use conversations_contract::attributed::mentioned;
use conversations_contract::{Block, Mark, PageRequest, Principal, Speakers, ask};
use view::accounts::Names;
use view::prelude::*;

use crate::Conversation;
use crate::hosted::Hosted;
use crate::message::{ChatMessage, agent};
use crate::room::room_of;

const SPEAKERS: u64 = 100;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Answers {
    AgentsAlone,
    APersonPerhaps,
    APerson,
}

struct Turns {
    of_each: BTreeMap<Principal, Answers>,
    of_the_others: Answers,
}

impl Turns {
    fn of(&self, agent: &Principal) -> Answers {
        let known = self.of_each.get(agent).copied();
        known.unwrap_or(self.of_the_others)
    }

    fn a_person_speaks(&mut self, named: Vec<Principal>) {
        if named.is_empty() {
            self.of_each
                .retain(|_, answers| *answers == Answers::APerson);
            self.of_the_others = self.of_the_others.max(Answers::APersonPerhaps);
        }
        let asked = named.into_iter().map(|named| (named, Answers::APerson));
        self.of_each.extend(asked);
    }

    fn an_agent_speaks(&mut self, author: &Principal, next: Option<&Principal>) {
        if self.of(author) == Answers::APersonPerhaps {
            self.of_each.insert(author.clone(), Answers::APerson);
        }
        let given_its_turn = next.filter(|next| self.of(next) == Answers::APersonPerhaps);
        if let Some(next) = given_its_turn {
            self.of_each.insert(next.clone(), Answers::AgentsAlone);
        }
    }
}

fn opens_by_naming(blocks: &[Block]) -> bool {
    let Some(Block::Paragraph(spans)) = blocks.first() else {
        return false;
    };
    let first_said = spans.iter().find(|span| !span.text.trim().is_empty());
    first_said.is_some_and(|span| {
        let mut marks = span.marks.iter();
        marks.any(|mark| matches!(mark, Mark::Mention(_)))
    })
}

pub(crate) fn are_among_agents(
    messages: &[ChatMessage],
    hosted: &Hosted,
    names: &Names,
    may_follow_a_persons_words: bool,
) -> Vec<bool> {
    let mut turns = Turns {
        of_each: BTreeMap::new(),
        of_the_others: match may_follow_a_persons_words {
            true => Answers::APerson,
            false => Answers::AgentsAlone,
        },
    };
    let told_by = hosted.told_by.map(Principal::Account);
    let told_by_an_agent = told_by.as_ref().filter(|by| agent(names, by));
    let of_each = messages.iter().map(|message| {
        if names.program(&message.from).is_some() {
            return false;
        }
        let named = mentioned(&message.blocks);
        if !agent(names, &message.from) {
            turns.a_person_speaks(named.map(Principal::Account).collect());
            return false;
        }
        let said_to = named.chain(hosted.said_to(message.seq));
        let named: Vec<Principal> = said_to.map(Principal::Account).collect();
        let next = named.iter().find(|named| agent(names, named));
        turns.an_agent_speaks(&message.from, next);
        let names_a_person = named.iter().any(|named| !agent(names, named));
        let is_put_to_an_agent =
            opens_by_naming(&message.blocks) || hosted.said_to(message.seq).next().is_some();
        let is_said_to_another = told_by_an_agent.is_some_and(|by| *by != message.from);
        let no_person_waits = turns.of(&message.from) == Answers::AgentsAlone;
        !names_a_person && (is_put_to_an_agent || (is_said_to_another && no_person_waits))
    });
    of_each.collect()
}

pub(crate) fn who_talks(run: &[ChatMessage]) -> Vec<Principal> {
    let authors = run.iter().map(|message| message.from.clone());
    let named = run.iter().flat_map(|message| mentioned(&message.blocks));
    let mut met = Vec::new();
    for one in authors.chain(named.map(Principal::Account)) {
        if !met.contains(&one) {
            met.push(one);
        }
    }
    met
}

fn everyone(spoken: Open<Speakers>) -> Option<Vec<u64>> {
    let speakers = spoken.read()?.speakers;
    let has_all = speakers.next.is_none();
    let accounts: Option<Vec<u64>> = (speakers.items.into_iter())
        .map(|speaker| speaker.account)
        .collect();
    accounts.filter(|_| has_all)
}

impl Conversation {
    pub(crate) fn settle_speakers(&mut self, cx: &mut Context<Self>) {
        let Some(room) = self.room.as_ref().filter(|_| self.said_alone) else {
            return;
        };
        let asked = ask::Speakers {
            at: crate::place::in_thread(&room.id, None),
            page: PageRequest::first(SPEAKERS),
        };
        cx.stand(
            self,
            |chat| &mut room_of(chat).speakers,
            asked,
            everyone,
            |_, _| {},
        );
    }

    pub(crate) fn may_hold_a_persons_words_above(&self) -> bool {
        let Some(room) = self.room.as_ref().filter(|room| room.has_older) else {
            return false;
        };
        let names = self.names();
        let is_a_person = |account: &u64| {
            let one = Principal::Account(*account);
            names.program(&one).is_none() && !agent(names, &one)
        };
        let speakers = room.speakers.ready().and_then(Option::as_ref);
        speakers.is_none_or(|speakers| speakers.iter().any(is_a_person))
    }
}
