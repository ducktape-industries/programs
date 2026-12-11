use std::collections::BTreeMap;

use ::program::Error;

use super::{Answering, Hears, Place, Said, Turn, Who, passed};
use crate::AccountNumber;

const PERSON: AccountNumber = 15;
const OTHER_PERSON: AccountNumber = 18;
const PROGRAM: AccountNumber = 165;
const TECH: AccountNumber = 21;
const CHIEF: AccountNumber = 17;
const REVIEWER: AccountNumber = 56;
const GRACE: AccountNumber = 66;

#[derive(Default)]
struct Fake {
    who: BTreeMap<AccountNumber, Who>,
    listening: Vec<AccountNumber>,
    last: Option<AccountNumber>,
    agents: Vec<AccountNumber>,
    answering: Vec<AccountNumber>,
    answering_around: Vec<AccountNumber>,
}

impl Fake {
    fn new() -> Fake {
        let mut fake = Fake::default();
        fake.who.insert(PERSON, Who::Person);
        fake.who.insert(OTHER_PERSON, Who::Person);
        fake.who.insert(PROGRAM, Who::Other);
        for agent in [TECH, CHIEF, REVIEWER, GRACE] {
            fake.who.insert(agent, Who::Agent(Hears::Unchosen));
        }
        fake
    }

    fn hears(mut self, agent: AccountNumber, hears: Hears) -> Fake {
        self.who.insert(agent, Who::Agent(hears));
        if matches!(hears, Hears::Listens | Hears::Whole) {
            self.listening.push(agent);
        }
        self
    }

    fn listens(self, agent: AccountNumber) -> Fake {
        self.hears(agent, Hears::Listens)
    }

    fn hears_whole(self, agent: AccountNumber) -> Fake {
        self.hears(agent, Hears::Whole)
    }

    fn person_listens(mut self, person: AccountNumber) -> Fake {
        self.listening.push(person);
        self
    }

    fn answered_last(mut self, agent: AccountNumber) -> Fake {
        self.last = Some(agent);
        self
    }

    fn in_room(mut self, accounts: &[AccountNumber]) -> Fake {
        self.agents = accounts.to_vec();
        self
    }

    fn answers(mut self, agent: AccountNumber) -> Fake {
        self.answering.push(agent);
        self
    }

    fn answers_around(mut self, agent: AccountNumber) -> Fake {
        self.answering_around.push(agent);
        self
    }
}

impl Place for Fake {
    fn who(&self, account: AccountNumber) -> Result<Who, Error> {
        Ok(self.who.get(&account).copied().unwrap_or(Who::Other))
    }

    fn listening(&self) -> Result<Vec<AccountNumber>, Error> {
        Ok(self.listening.clone())
    }

    fn last_responder(&self) -> Result<Option<AccountNumber>, Error> {
        Ok(self.last)
    }

    fn agents(&self) -> Result<Vec<AccountNumber>, Error> {
        Ok(self.agents.clone())
    }

    fn answering(&self) -> Result<Answering, Error> {
        Ok(Answering {
            at_its_part: self.answering.clone(),
            around_it_nearest_first: vec![self.answering_around.clone()],
        })
    }
}

fn top(author: AccountNumber) -> Said<'static> {
    let by_person = [PERSON, OTHER_PERSON].contains(&author);
    Said {
        author: Some(author),
        by_person,
        top_level: true,
        in_room: true,
        tags: &[],
        notice: false,
        calls_agents: false,
        direct_peers: None,
    }
}

fn reply(author: AccountNumber) -> Said<'static> {
    Said {
        top_level: false,
        in_room: false,
        ..top(author)
    }
}

fn in_discussion(author: AccountNumber) -> Said<'static> {
    Said {
        in_room: false,
        ..top(author)
    }
}

fn turn(said: Said, place: &Fake) -> Turn {
    passed(&said, place).unwrap()
}

#[test]
fn a_direct_message_passes_to_the_other_peer_when_it_is_an_agent_whatever_it_chose() {
    let place = Fake::new().hears(TECH, Hears::Off);
    let peers = [PERSON, TECH];
    let said = Said {
        direct_peers: Some(&peers),
        ..top(PERSON)
    };
    assert_eq!(turn(said, &place), Turn::One(TECH));
    let tagging = [CHIEF];
    let between_agents = [TECH, CHIEF];
    let said = Said {
        direct_peers: Some(&between_agents),
        tags: &tagging,
        ..top(TECH)
    };
    assert_eq!(turn(said, &place), Turn::One(CHIEF));
    let said = Said {
        direct_peers: Some(&peers),
        ..top(TECH)
    };
    assert_eq!(turn(said, &place), Turn::Nobody, "a person takes no turn");
}

#[test]
fn a_persons_top_level_agents_call_passes_to_every_agent_of_the_place_but_those_off() {
    let place = Fake::new()
        .hears(GRACE, Hears::Off)
        .in_room(&[TECH, CHIEF, GRACE]);
    let tags = [REVIEWER];
    let said = Said {
        calls_agents: true,
        tags: &tags,
        ..top(PERSON)
    };
    assert_eq!(turn(said, &place), Turn::Agents(vec![TECH, CHIEF]));
    let only_off = Fake::new().hears(GRACE, Hears::Off).in_room(&[GRACE]);
    let said = Said {
        calls_agents: true,
        ..top(PERSON)
    };
    assert_eq!(turn(said, &only_off), Turn::Nobody);
}

#[test]
fn an_agents_call_by_an_agent_is_no_tag_and_passes_nothing() {
    let place = Fake::new().listens(CHIEF).in_room(&[TECH, CHIEF]);
    let said = Said {
        calls_agents: true,
        ..top(TECH)
    };
    assert_eq!(turn(said, &place), Turn::Nobody);
}

#[test]
fn a_persons_agents_call_in_a_thread_is_an_untagged_reply() {
    let place = Fake::new()
        .listens(CHIEF)
        .answered_last(REVIEWER)
        .in_room(&[TECH, CHIEF, REVIEWER]);
    let said = Said {
        calls_agents: true,
        ..reply(PERSON)
    };
    assert_eq!(turn(said, &place), Turn::One(REVIEWER));
}

#[test]
fn a_tag_passes_to_the_first_tagged_agent_past_people_the_author_and_agents_off() {
    let place = Fake::new()
        .hears(CHIEF, Hears::Off)
        .hears(REVIEWER, Hears::Mentions);
    let tags = [OTHER_PERSON, TECH, CHIEF, REVIEWER, GRACE];
    let said = Said {
        tags: &tags,
        ..top(TECH)
    };
    assert_eq!(turn(said, &place), Turn::Tagged(REVIEWER));
    let said = Said {
        tags: &tags,
        ..reply(PERSON)
    };
    assert_eq!(turn(said, &place), Turn::Tagged(TECH));
}

#[test]
fn tags_naming_no_agent_pass_nothing_however_the_place_listens() {
    let place = Fake::new().listens(TECH).answered_last(TECH);
    let tags = [OTHER_PERSON];
    let said = Said {
        tags: &tags,
        ..top(PERSON)
    };
    assert_eq!(turn(said, &place), Turn::Nobody);
    let off = Fake::new().hears(TECH, Hears::Off);
    let tags = [TECH];
    let said = Said {
        tags: &tags,
        ..top(PERSON)
    };
    assert_eq!(turn(said, &off), Turn::Nobody);
}

#[test]
fn a_notice_passes_to_every_agent_it_concerns_past_people_its_sender_and_agents_off() {
    let place = Fake::new()
        .listens(GRACE)
        .hears(CHIEF, Hears::Off)
        .hears(REVIEWER, Hears::Mentions);
    let concerns = [PERSON, REVIEWER, CHIEF, TECH];
    let said = Said {
        tags: &concerns,
        notice: true,
        ..top(PROGRAM)
    };
    assert_eq!(turn(said, &place), Turn::Agents(vec![REVIEWER, TECH]));
    let by_tech = Said {
        tags: &concerns,
        notice: true,
        ..reply(TECH)
    };
    assert_eq!(turn(by_tech, &place), Turn::Agents(vec![REVIEWER]));
}

#[test]
fn a_notice_concerning_no_agent_passes_nothing_however_the_place_listens() {
    let place = Fake::new().listens(TECH).answered_last(TECH);
    let concerns = [OTHER_PERSON];
    let said = Said {
        tags: &concerns,
        notice: true,
        ..top(PERSON)
    };
    assert_eq!(turn(said, &place), Turn::Nobody);
    let said = Said {
        notice: true,
        ..top(PERSON)
    };
    assert_eq!(turn(said, &place), Turn::Nobody);
}

#[test]
fn an_untagged_message_not_by_a_person_passes_nothing() {
    let place = Fake::new().listens(CHIEF).answered_last(REVIEWER);
    assert_eq!(turn(top(TECH), &place), Turn::Nobody);
    assert_eq!(turn(reply(TECH), &place), Turn::Nobody);
    assert_eq!(turn(top(PROGRAM), &place), Turn::Nobody);
    let by_root = Said {
        author: None,
        by_person: false,
        ..top(PERSON)
    };
    assert_eq!(turn(by_root, &place), Turn::Nobody);
}

#[test]
fn a_persons_untagged_top_level_message_passes_to_the_listener_that_answered_last() {
    let place = Fake::new()
        .listens(TECH)
        .listens(CHIEF)
        .answered_last(CHIEF);
    assert_eq!(turn(top(PERSON), &place), Turn::One(CHIEF));
}

#[test]
fn else_to_the_agent_that_chose_listen_first() {
    let place = Fake::new()
        .person_listens(OTHER_PERSON)
        .listens(TECH)
        .listens(CHIEF)
        .answered_last(REVIEWER);
    assert_eq!(turn(top(PERSON), &place), Turn::One(TECH));
    let unanswered = Fake::new().listens(CHIEF).listens(TECH);
    assert_eq!(turn(top(PERSON), &unanswered), Turn::One(CHIEF));
}

#[test]
fn with_no_listening_agent_a_top_level_message_passes_to_the_last_responder() {
    let place = Fake::new()
        .person_listens(OTHER_PERSON)
        .answered_last(REVIEWER);
    assert_eq!(turn(top(PERSON), &place), Turn::One(REVIEWER));
    assert_eq!(turn(top(PERSON), &Fake::new()), Turn::Nobody);
}

#[test]
fn a_persons_untagged_reply_passes_to_the_threads_last_responder_not_the_listeners() {
    let place = Fake::new().listens(CHIEF).answered_last(TECH);
    assert_eq!(turn(reply(PERSON), &place), Turn::One(TECH));
    let unanswered = Fake::new().listens(CHIEF);
    assert_eq!(turn(reply(PERSON), &unanswered), Turn::Nobody);
}

#[test]
fn a_persons_untagged_reply_no_agent_takes_passes_to_the_owner_hearing_the_place_whole() {
    let place = Fake::new().hears_whole(TECH).listens(CHIEF);
    assert_eq!(turn(top(PERSON), &place), Turn::One(TECH));
    assert_eq!(turn(reply(PERSON), &place), Turn::One(TECH));
    assert_eq!(turn(reply(GRACE), &place), Turn::Nobody);
    let answered = Fake::new().hears_whole(TECH).answered_last(CHIEF);
    assert_eq!(turn(reply(PERSON), &answered), Turn::One(CHIEF));
    let cut = Fake::new()
        .hears_whole(TECH)
        .hears(CHIEF, Hears::Mentions)
        .answered_last(CHIEF);
    assert_eq!(turn(reply(PERSON), &cut), Turn::One(TECH));
}

#[test]
fn an_agent_cut_to_mentions_or_off_never_takes_an_untagged_message() {
    for hears in [Hears::Mentions, Hears::Off] {
        let place = Fake::new().hears(TECH, hears).answered_last(TECH);
        assert_eq!(turn(top(PERSON), &place), Turn::Nobody, "{hears:?}");
        assert_eq!(turn(reply(PERSON), &place), Turn::Nobody, "{hears:?}");
    }
}

#[test]
fn in_a_discussion_the_agent_that_answered_last_takes_an_untagged_word_over_the_owner() {
    let place = Fake::new().hears_whole(CHIEF).answered_last(TECH);
    assert_eq!(turn(in_discussion(PERSON), &place), Turn::One(TECH));
    assert_eq!(
        turn(top(PERSON), &place),
        Turn::One(CHIEF),
        "a room's top level still goes to whoever listens"
    );
}

#[test]
fn in_a_discussion_no_one_answered_last_in_the_owner_hearing_it_whole_takes_it() {
    let place = Fake::new().hears_whole(CHIEF).listens(GRACE);
    assert_eq!(turn(in_discussion(PERSON), &place), Turn::One(CHIEF));
    let cut_to_mentions = Fake::new()
        .hears_whole(CHIEF)
        .hears(TECH, Hears::Mentions)
        .answered_last(TECH);
    assert_eq!(
        turn(in_discussion(PERSON), &cut_to_mentions),
        Turn::One(CHIEF)
    );
}

#[test]
fn in_a_discussion_a_tag_and_an_agents_call_still_decide_over_who_answered_last() {
    let place = Fake::new()
        .hears_whole(CHIEF)
        .answered_last(TECH)
        .in_room(&[TECH, CHIEF]);
    let tags = [REVIEWER];
    let tagged = Said {
        tags: &tags,
        ..in_discussion(PERSON)
    };
    assert_eq!(turn(tagged, &place), Turn::Tagged(REVIEWER));
    let calling = Said {
        calls_agents: true,
        ..in_discussion(PERSON)
    };
    assert_eq!(turn(calling, &place), Turn::Agents(vec![TECH, CHIEF]));
    assert_eq!(
        turn(in_discussion(TECH), &place),
        Turn::Nobody,
        "an agent's untagged word wakes no one"
    );
}

#[test]
fn at_a_rooms_top_level_the_agent_answering_there_takes_it_over_an_earlier_responder() {
    let place = Fake::new().answers(TECH).answered_last(REVIEWER);
    assert_eq!(turn(top(PERSON), &place), Turn::One(TECH));
    let listened = Fake::new()
        .answers(TECH)
        .listens(CHIEF)
        .answered_last(CHIEF);
    assert_eq!(turn(top(PERSON), &listened), Turn::One(TECH));
    let unanswered = Fake::new().answered_last(REVIEWER);
    assert_eq!(turn(reply(PERSON), &unanswered), Turn::One(REVIEWER));
}

#[test]
fn in_a_discussion_the_agent_that_wrote_last_takes_it_over_the_agent_answering_there() {
    let place = Fake::new().answers(TECH).answered_last(REVIEWER);
    assert_eq!(turn(reply(PERSON), &place), Turn::One(REVIEWER));
    assert_eq!(turn(in_discussion(PERSON), &place), Turn::One(REVIEWER));
    let no_one_wrote = Fake::new().answers(TECH);
    assert_eq!(turn(in_discussion(PERSON), &no_one_wrote), Turn::One(TECH));
    let cut_to_mentions = Fake::new()
        .answers(TECH)
        .hears(REVIEWER, Hears::Mentions)
        .answered_last(REVIEWER);
    assert_eq!(turn(reply(PERSON), &cut_to_mentions), Turn::One(TECH));
}

#[test]
fn of_several_agents_answering_there_the_first_to_say_so_takes_it() {
    let place = Fake::new().answers(TECH).answers(REVIEWER);
    assert_eq!(turn(reply(PERSON), &place), Turn::One(TECH));
    let room = place.answered_last(REVIEWER);
    assert_eq!(turn(top(PERSON), &room), Turn::One(TECH));
}

#[test]
fn a_thread_whose_answerers_all_turned_it_off_passes_as_an_unanswered_thread_does() {
    let place = Fake::new()
        .answers(GRACE)
        .hears(GRACE, Hears::Off)
        .answers_around(TECH)
        .answered_last(REVIEWER);
    assert_eq!(turn(reply(PERSON), &place), Turn::One(REVIEWER));
    let unanswered = Fake::new()
        .answers(GRACE)
        .hears(GRACE, Hears::Off)
        .answers_around(TECH);
    assert_eq!(turn(reply(PERSON), &unanswered), Turn::One(TECH));
    let thread_first = Fake::new().answers(GRACE).answers_around(TECH);
    assert_eq!(turn(reply(PERSON), &thread_first), Turn::One(GRACE));
}

#[test]
fn an_untagged_reply_goes_to_the_agent_it_answers_before_the_answerer_around_it() {
    let place = Fake::new()
        .listens(CHIEF)
        .answers_around(TECH)
        .answered_last(CHIEF);
    assert_eq!(turn(reply(PERSON), &place), Turn::One(CHIEF));
    let part_as_thread = Fake::new().answers_around(TECH).answered_last(REVIEWER);
    assert_eq!(
        turn(in_discussion(PERSON), &part_as_thread),
        Turn::One(REVIEWER)
    );
    let cut = Fake::new()
        .hears(CHIEF, Hears::Mentions)
        .answers_around(TECH)
        .answered_last(CHIEF);
    assert_eq!(turn(reply(PERSON), &cut), Turn::One(TECH));
    let unanswered = Fake::new().listens(CHIEF).answers_around(TECH);
    assert_eq!(turn(reply(PERSON), &unanswered), Turn::One(TECH));
    let before_the_owner = Fake::new().hears_whole(CHIEF).answers_around(TECH);
    assert_eq!(turn(reply(PERSON), &before_the_owner), Turn::One(TECH));
}

#[test]
fn an_agent_answering_there_takes_no_tag_of_another_no_agents_word_and_nothing_once_off() {
    let tagged = Said {
        tags: &[CHIEF],
        ..reply(PERSON)
    };
    let place = Fake::new().answers(TECH);
    assert_eq!(turn(tagged, &place), Turn::Tagged(CHIEF));
    assert_eq!(turn(reply(GRACE), &place), Turn::Nobody);
    let mentions = Fake::new().answers(TECH).hears(TECH, Hears::Mentions);
    assert_eq!(turn(reply(PERSON), &mentions), Turn::One(TECH));
    let off = Fake::new()
        .answers(TECH)
        .hears(TECH, Hears::Off)
        .answered_last(REVIEWER);
    assert_eq!(turn(reply(PERSON), &off), Turn::One(REVIEWER));
}

#[test]
fn a_notice_in_a_direct_room_passes_only_to_the_agents_it_concerns() {
    let place = Fake::new();
    let between_agents = [TECH, CHIEF];
    let said = Said {
        direct_peers: Some(&between_agents),
        notice: true,
        ..top(TECH)
    };
    assert_eq!(turn(said, &place), Turn::Nobody);
    let concerns = [CHIEF];
    let said = Said {
        direct_peers: Some(&between_agents),
        tags: &concerns,
        notice: true,
        ..top(TECH)
    };
    assert_eq!(turn(said, &place), Turn::Agents(vec![CHIEF]));
}
