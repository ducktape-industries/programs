use std::collections::BTreeMap;

use ::program::Error;

use identity_role::{AccountNumber, Standing};

use super::{Answering, Hears, Place, Said, Turn, Who, left_to, passed};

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
    heard_its_author: Option<AccountNumber>,
    reached: Vec<AccountNumber>,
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

    fn heard_its_author(mut self, agent: AccountNumber) -> Fake {
        self.heard_its_author = Some(agent);
        self
    }

    fn reaching(mut self, accounts: &[AccountNumber]) -> Fake {
        self.reached = accounts.to_vec();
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

    fn heard_its_author(&self) -> Result<Option<AccountNumber>, Error> {
        Ok(self.heard_its_author)
    }

    fn reached(&self) -> Result<Vec<AccountNumber>, Error> {
        Ok(self.reached.clone())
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
        in_room: true,
        tags: &[],
        calls_agents: false,
        calls_people: false,
        handed_the_turn_by: &[],
    }
}

fn reply(author: AccountNumber) -> Said<'static> {
    Said {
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
fn a_dm_agent_peer_takes_a_persons_word_and_an_agents_untagged_word_goes_nowhere() {
    let place = Fake::new().hears_whole(TECH);
    assert_eq!(turn(top(PERSON), &place), Turn::One(TECH));
    let between_agents = Fake::new().hears_whole(TECH);
    assert_eq!(
        turn(top(CHIEF), &between_agents),
        Turn::Nobody,
        "an agent no agent handed the turn, ending its word untagged, hands it to no one"
    );
    let tagging = [TECH];
    let said = Said {
        tags: &tagging,
        ..top(CHIEF)
    };
    assert_eq!(turn(said, &between_agents), Turn::Tagged(vec![TECH]));
}

#[test]
fn a_persons_call_passes_to_every_agent_it_reaches_but_those_off_wherever_it_is_said() {
    let place = Fake::new()
        .hears(GRACE, Hears::Off)
        .answered_last(CHIEF)
        .reaching(&[OTHER_PERSON, TECH, CHIEF, GRACE]);
    let tags = [CHIEF, REVIEWER];
    for calls_people in [true, false] {
        for said_there in [top(PERSON), reply(PERSON), in_discussion(PERSON)] {
            let said = Said {
                calls_agents: true,
                calls_people,
                ..said_there
            };
            assert_eq!(turn(said, &place), Turn::Agents(vec![TECH, CHIEF]));
            let tagging_beside_it = Said {
                tags: &tags,
                ..said
            };
            assert_eq!(
                turn(tagging_beside_it, &place),
                Turn::Agents(vec![TECH, CHIEF, REVIEWER]),
                "one tagged beside the call wakes too, and one both name wakes once"
            );
        }
    }
}

#[test]
fn a_call_that_reaches_no_agent_is_an_untagged_word_where_it_is_said_to_people_too() {
    let place = Fake::new()
        .hears(GRACE, Hears::Off)
        .listens(TECH)
        .reaching(&[OTHER_PERSON, GRACE]);
    let to_agents_alone = Said {
        calls_agents: true,
        ..top(PERSON)
    };
    assert_eq!(turn(to_agents_alone, &place), Turn::Nobody);
    let to_people_too = Said {
        calls_people: true,
        ..to_agents_alone
    };
    assert_eq!(turn(to_people_too, &place), Turn::One(TECH));
}

#[test]
fn an_agents_call_by_an_agent_is_no_tag_and_passes_nothing() {
    let place = Fake::new().listens(CHIEF);
    for calls_people in [true, false] {
        let said = Said {
            calls_agents: true,
            calls_people,
            ..top(TECH)
        };
        assert_eq!(turn(said, &place), Turn::Nobody);
    }
}

#[test]
fn a_message_passes_to_every_agent_it_tags_but_people_its_author_and_agents_off() {
    let place = Fake::new()
        .hears(CHIEF, Hears::Off)
        .hears(REVIEWER, Hears::Mentions);
    let tags = [OTHER_PERSON, TECH, CHIEF, REVIEWER, GRACE];
    let said = Said {
        tags: &tags,
        ..top(TECH)
    };
    assert_eq!(turn(said, &place), Turn::Tagged(vec![REVIEWER, GRACE]));
    let said = Said {
        tags: &tags,
        ..reply(PERSON)
    };
    let every = Turn::Tagged(vec![TECH, REVIEWER, GRACE]);
    assert_eq!(turn(said, &place), every);
}

#[test]
fn a_suspended_or_revoked_agent_takes_no_turn_by_a_tag_or_by_having_answered_last() {
    for standing in [Standing::Suspended, Standing::Revoked] {
        let mut place = Fake::new().answered_last(GRACE);
        place.who.insert(GRACE, Who::Stopped(standing));
        let both = [GRACE, REVIEWER];
        let said = Said {
            tags: &both,
            ..top(TECH)
        };
        assert_eq!(turn(said, &place), Turn::Tagged(vec![REVIEWER]));
        let only_stopped = [GRACE];
        let said = Said {
            tags: &only_stopped,
            ..top(TECH)
        };
        assert_eq!(turn(said, &place), Turn::Nobody);
        assert_eq!(turn(reply(PERSON), &place), Turn::Nobody);
    }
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
fn a_programs_notice_passes_to_every_agent_it_tags_but_people_and_agents_off() {
    let place = Fake::new()
        .listens(GRACE)
        .hears(CHIEF, Hears::Off)
        .hears(REVIEWER, Hears::Mentions);
    let tags = [PERSON, CHIEF, REVIEWER, TECH];
    let said = Said {
        tags: &tags,
        ..top(PROGRAM)
    };
    assert_eq!(turn(said, &place), Turn::Tagged(vec![REVIEWER, TECH]));
}

#[test]
fn a_programs_notice_tagging_no_agent_passes_nothing_however_the_place_listens() {
    let place = Fake::new().listens(TECH).answered_last(TECH);
    let tags = [OTHER_PERSON];
    let said = Said {
        tags: &tags,
        ..top(PROGRAM)
    };
    assert_eq!(turn(said, &place), Turn::Nobody);
    assert_eq!(turn(top(PROGRAM), &place), Turn::Nobody);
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
fn what_an_agent_cant_answer_goes_to_the_listener_an_untagged_word_goes_to_but_those_passed_over() {
    let place = Fake::new()
        .listens(CHIEF)
        .listens(TECH)
        .listens(GRACE)
        .hears(REVIEWER, Hears::Mentions)
        .answered_last(GRACE);
    let to = |passed_over: &[AccountNumber]| left_to(Some(PERSON), &place, passed_over).unwrap();
    assert_eq!(to(&[REVIEWER]), Some(GRACE), "the one that answered last");
    assert_eq!(to(&[GRACE]), Some(CHIEF), "else the first to listen");
    assert_eq!(to(&[GRACE, CHIEF, TECH]), None);
    assert_eq!(left_to(Some(CHIEF), &place, &[GRACE]).unwrap(), Some(TECH));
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
fn what_a_person_adds_under_their_own_message_goes_to_the_agent_it_went_to() {
    let went_to = || Fake::new().listens(CHIEF).heard_its_author(CHIEF);
    assert_eq!(turn(reply(PERSON), &went_to()), Turn::One(CHIEF));
    let answered = went_to().answered_last(TECH);
    assert_eq!(turn(reply(PERSON), &answered), Turn::One(TECH));
    let bound = went_to().answers(TECH);
    assert_eq!(turn(reply(PERSON), &bound), Turn::One(TECH));
    let around = went_to().answers_around(TECH).hears_whole(GRACE);
    assert_eq!(turn(reply(PERSON), &around), Turn::One(CHIEF));
    let turned_off = went_to().hears(CHIEF, Hears::Off);
    assert_eq!(turn(reply(PERSON), &turned_off), Turn::Nobody);
}

#[test]
fn a_persons_untagged_reply_no_agent_takes_passes_to_the_owner_hearing_the_place_whole() {
    let place = Fake::new().hears_whole(TECH).listens(CHIEF);
    assert_eq!(turn(top(PERSON), &place), Turn::One(TECH));
    assert_eq!(turn(reply(PERSON), &place), Turn::One(TECH));
    assert_eq!(turn(reply(GRACE), &place), Turn::Nobody);
    let answered = Fake::new().hears_whole(TECH).answered_last(CHIEF);
    assert_eq!(turn(reply(PERSON), &answered), Turn::One(CHIEF));
    let turned_off = Fake::new()
        .hears_whole(TECH)
        .hears(CHIEF, Hears::Off)
        .answered_last(CHIEF);
    assert_eq!(turn(reply(PERSON), &turned_off), Turn::One(TECH));
}

#[test]
fn an_agent_cut_to_mentions_takes_the_answer_to_its_own_word_and_no_other_word_of_the_room() {
    let mentions = Fake::new().hears(TECH, Hears::Mentions).answered_last(TECH);
    assert_eq!(turn(top(PERSON), &mentions), Turn::Nobody);
    assert_eq!(turn(reply(PERSON), &mentions), Turn::One(TECH));
    assert_eq!(turn(in_discussion(PERSON), &mentions), Turn::One(TECH));
    let off = Fake::new().hears(TECH, Hears::Off).answered_last(TECH);
    assert_eq!(turn(top(PERSON), &off), Turn::Nobody);
    assert_eq!(turn(reply(PERSON), &off), Turn::Nobody);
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
    let turned_off = Fake::new()
        .hears_whole(CHIEF)
        .hears(TECH, Hears::Off)
        .answered_last(TECH);
    assert_eq!(turn(in_discussion(PERSON), &turned_off), Turn::One(CHIEF));
}

#[test]
fn in_a_discussion_a_tag_and_an_agents_call_still_decide_over_who_answered_last() {
    let place = Fake::new()
        .hears_whole(CHIEF)
        .answered_last(TECH)
        .reaching(&[TECH, CHIEF]);
    let tags = [REVIEWER];
    let tagged = Said {
        tags: &tags,
        ..in_discussion(PERSON)
    };
    assert_eq!(turn(tagged, &place), Turn::Tagged(vec![REVIEWER]));
    let calling = Said {
        calls_agents: true,
        ..in_discussion(PERSON)
    };
    assert_eq!(turn(calling, &place), Turn::Agents(vec![TECH, CHIEF]));
    assert_eq!(
        turn(in_discussion(TECH), &place),
        Turn::Nobody,
        "an agent's untagged word no agent handed it wakes no one"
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
    let turned_off = Fake::new()
        .answers(TECH)
        .hears(REVIEWER, Hears::Off)
        .answered_last(REVIEWER);
    assert_eq!(turn(reply(PERSON), &turned_off), Turn::One(TECH));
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
    let turned_off = Fake::new()
        .hears(CHIEF, Hears::Off)
        .answers_around(TECH)
        .answered_last(CHIEF);
    assert_eq!(turn(reply(PERSON), &turned_off), Turn::One(TECH));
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
    assert_eq!(turn(tagged, &place), Turn::Tagged(vec![CHIEF]));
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
fn an_agents_untagged_word_hands_the_turn_back_to_the_agent_whose_tag_gave_it_and_no_further() {
    let place = Fake::new().listens(CHIEF).answered_last(REVIEWER);
    let answering_grace = Said {
        handed_the_turn_by: &[GRACE],
        ..reply(TECH)
    };
    assert_eq!(turn(answering_grace, &place), Turn::HandedBack(vec![GRACE]));
    let at_the_top = Said {
        handed_the_turn_by: &[GRACE],
        ..top(TECH)
    };
    assert_eq!(turn(at_the_top, &place), Turn::HandedBack(vec![GRACE]));
    assert_eq!(
        turn(reply(GRACE), &place),
        Turn::Nobody,
        "grace's untagged answer back was handed no turn by a tag, so it hands none"
    );
}

#[test]
fn a_word_that_answers_several_agents_hands_the_turn_back_to_each_once() {
    let place = Fake::new().hears(REVIEWER, Hears::Off);
    let answering_all = Said {
        handed_the_turn_by: &[CHIEF, REVIEWER, GRACE, CHIEF],
        ..top(TECH)
    };
    let back = Turn::HandedBack(vec![CHIEF, GRACE]);
    assert_eq!(turn(answering_all, &place), back);
}

#[test]
fn a_tag_in_an_agents_word_still_decides_over_the_agent_that_handed_it_the_turn() {
    let tags = [REVIEWER];
    let tagging = Said {
        tags: &tags,
        handed_the_turn_by: &[GRACE],
        ..reply(TECH)
    };
    assert_eq!(turn(tagging, &Fake::new()), Turn::Tagged(vec![REVIEWER]));
}

#[test]
fn a_handing_agent_takes_the_answer_to_its_tag_unless_it_turned_the_place_off() {
    let answering_grace = Said {
        handed_the_turn_by: &[GRACE],
        ..reply(TECH)
    };
    let mentions = Fake::new().hears(GRACE, Hears::Mentions);
    let back = Turn::HandedBack(vec![GRACE]);
    assert_eq!(turn(answering_grace, &mentions), back);
    let off = Fake::new().hears(GRACE, Hears::Off);
    assert_eq!(turn(answering_grace, &off), Turn::Nobody);
}

#[test]
fn a_persons_untagged_word_is_passed_as_before_whoever_handed_the_turn() {
    let place = Fake::new().answered_last(TECH);
    let by_person = Said {
        handed_the_turn_by: &[GRACE],
        ..reply(PERSON)
    };
    assert_eq!(turn(by_person, &place), Turn::One(TECH));
}
