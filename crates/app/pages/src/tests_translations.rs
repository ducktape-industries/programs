//! A page put into other languages over a MockHost: whom a reader's ask goes to and how often, what comes
//! back part by part, what an edit of the page leaves standing, and who may write one.
use std::cell::RefCell;
use std::rc::Rc;

use ::program::implements::Called;
use ::program::{Env, Error, MockHost, Program, Sibling, code};
use abi::open::Open;
use agents_trait::{AskableAgent, Query as Asked, Which, Whom, Work};
use messaging_trait::{Post, Said};
use notifications_trait::Report;
use notifier_trait::{Actor, Reason};
use resource_trait::{Access, Posting};
use store::standings::{LinkStandings, Stage};

use crate::state::TRANSLATED;
use crate::tests_kept::{
    ORTHORY, TECH, beside_a_workspace, make, orthory_keeps_page_seven, told, with_workspace,
};
use crate::*;

const PAGE: PageId = 8;
const KEPT: PageId = 7;
const READER: u64 = 18;
const AGENTS: &str = "runs-agents";
const LINKS: &str = "links-networks";
const WORDS: &str = "The van leaves at nine.\n\n- Pack the [list](https://example.org/list)\n  - Boxes\n- `cargo run`\n\nThanks";

#[derive(Default)]
struct Agents {
    answers: Vec<u64>,
    at_work: Vec<u64>,
}

impl Agents {
    fn said(&self, request: &[u8]) -> Vec<u8> {
        let asked = Called::opened::<agents_trait::Op, Asked>(request);
        let said = match asked.expect("whoever runs the agents is asked by its trait") {
            Asked::Askable { of, .. } => {
                let agents = self.answers.iter().filter(|agent| match &of {
                    Whom::Anyone => true,
                    Whom::These(these) => these.contains(agent),
                    Whom::Named(_) => false,
                });
                let items = agents.map(|agent| AskableAgent {
                    agent: *agent,
                    name: "an agent".into(),
                });
                agents_trait::Reply::Askable(PageRows {
                    items: items.collect(),
                    next: None,
                })
            }
            Asked::At {
                which: Which::Link(link),
                ..
            } => {
                assert!(link.ends_with("/8/in/ko"), "{link}");
                let works = self.at_work.iter().map(|agent| Work::of(*agent, 1));
                agents_trait::Reply::At(PageRows {
                    items: works.map(|work| Open::of(&work)).collect(),
                    next: None,
                })
            }
            other => panic!("pages asks whom a reader may ask and who is at it, not {other:?}"),
        };
        abi::encode(&said)
    }
}

struct World {
    host: MockHost,
    agents: Rc<RefCell<Agents>>,
}

fn world() -> World {
    let host = beside_a_workspace(orthory_keeps_page_seven);
    let agents = Rc::new(RefCell::new(Agents {
        answers: vec![TECH],
        at_work: Vec::new(),
    }));
    let asked = agents.clone();
    let runs_agents: Sibling = Box::new(move |_, request| Ok(asked.borrow().said(request)));
    let links_networks: Sibling = Box::new(|_, _| {
        let here = crosspond_trait::mock::home([7; 32]);
        Ok(abi::encode(&crosspond_trait::Reply::Here(here)))
    });
    let siblings = [
        (AGENTS.to_owned(), runs_agents),
        (LINKS.to_owned(), links_networks),
    ];
    host.borrow_mut().siblings.extend(siblings);
    World { host, agents }
}

fn by(account: u64) -> Env {
    let env = MockHost::env(PROGRAM).signed(vec![account as u8; 32], Some(account));
    let env = with_workspace(env);
    let roles = (env.roles.iter())
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([
            (agents_trait::NAME.to_owned(), AGENTS.to_owned()),
            (
                notifications_trait::NAME.to_owned(),
                attribution::PROGRAM.to_owned(),
            ),
            (abi::role::CROSSPOND.to_owned(), LINKS.to_owned()),
        ])
        .collect();
    Env {
        roles,
        time: 5_000,
        ..env
    }
}

fn korean() -> String {
    "ko".to_owned()
}

fn in_korean(parts: &[PartToTranslate]) -> Vec<TranslatedPart> {
    let parts = parts.iter().map(|part| TranslatedPart {
        block: part.block,
        of: part.of.clone(),
        text: Some(format!("{} 입니다", part.text)),
    });
    parts.collect()
}

fn texts(to_do: &ToTranslate) -> Vec<&str> {
    to_do.parts.iter().map(|part| part.text.as_str()).collect()
}

impl World {
    fn does(&self, account: u64, op: Op) -> Result<Vec<u8>, Error> {
        let ctx = self.host.exec(by(account));
        self.host.attempt(|| Pages::execute(&ctx, op))?;
        Ok(self.host.take_output())
    }

    fn made_by(&self, account: u64, page: PageId, place: Place) {
        self.does(account, make(page, place)).unwrap();
        let written = Op::WriteMarkdown {
            page,
            parent: None,
            after: None,
            tag: 1,
            text: WORDS.into(),
        };
        self.does(account, written).unwrap();
        self.host.take_emitted();
    }

    fn asks(&self, reader: u64) -> Result<Option<u64>, Error> {
        let op = Op::AskTranslation {
            page: PAGE,
            language: "KO".into(),
        };
        let said = self.does(reader, op)?;
        Ok(abi::decode(&said).unwrap())
    }

    fn sends(
        &self,
        account: u64,
        page: PageId,
        parts: Vec<TranslatedPart>,
    ) -> Result<Translated, Error> {
        let op = Op::Translate {
            page,
            language: korean(),
            parts,
        };
        let said = self.does(account, op)?;
        Ok(abi::decode(&said).unwrap())
    }

    fn notices(&self) -> Vec<Post> {
        self.tells().0
    }

    fn tells(&self) -> (Vec<Post>, Vec<Report>) {
        let (mut posts, mut reports) = (Vec::new(), Vec::new());
        for emitted in self.host.take_emitted() {
            let payload = &emitted.message.payload;
            let said = Called::opened::<messaging_trait::Op, messaging_trait::Op>(payload);
            if let Some(messaging_trait::Op::Post(post)) = said {
                posts.push(post);
            }
            let told = Called::opened::<notifications_trait::Op, notifications_trait::Op>(payload);
            reports.extend(told.into_iter().flat_map(notifications_trait::Op::reported));
        }
        (posts, reports)
    }

    fn reads(&self, reader: u64, query: Query) -> Result<Reply, Error> {
        let env = Env {
            sender: None,
            ..by(reader)
        };
        Pages::query(&self.host.query(env), query)
    }

    fn to_do(&self, page: PageId) -> ToTranslate {
        let query = Query::ToTranslate {
            page,
            language: korean(),
        };
        match self.reads(ORTHORY, query).unwrap() {
            Reply::ToTranslate(to_do) => to_do,
            other => panic!("{other:?}"),
        }
    }

    fn in_korean(&self) -> Vec<TranslatedBlock> {
        let query = Query::Translated {
            page: PAGE,
            language: korean(),
            list: PageRequest::every(),
        };
        match self.reads(READER, query).unwrap() {
            Reply::Translated(rows) => rows.items,
            other => panic!("{other:?}"),
        }
    }

    fn language(&self) -> PageLanguage {
        let query = Query::Translations {
            page: PAGE,
            list: PageRequest::every(),
        };
        match self.reads(READER, query).unwrap() {
            Reply::Translations(rows) => rows.items.into_iter().next().unwrap(),
            other => panic!("{other:?}"),
        }
    }

    fn stage(&self) -> Option<Stage> {
        let query = Query::LinkStandings(LinkStandings {
            paths: vec![translation_path(PAGE, "ko")],
            page: PageRequest::every(),
        });
        match self.reads(READER, query).unwrap() {
            Reply::LinkStandings(stood) => {
                let (_, standing) = stood.items.into_iter().next()?;
                standing.map(|standing| standing.stage)
            }
            other => panic!("{other:?}"),
        }
    }

    fn talked_about(&self) -> Option<Access> {
        let ctx = self.host.query(by(READER));
        <Pages as resource_trait::Resources>::access(&ctx, TRANSLATION, "8.ko").unwrap()
    }

    fn edits(&self, edit: BlockEdit) {
        let op = Op::Edit {
            page: PAGE,
            tag: 2,
            edits: vec![edit],
        };
        self.does(ORTHORY, op).unwrap();
        self.host.take_emitted();
    }

    fn types_before(&self, block: BlockId, words: &str) {
        let query = Query::Blocks {
            page: PAGE,
            list: PageRequest::every(),
        };
        let Reply::Blocks(rows) = self.reads(ORTHORY, query).unwrap() else {
            panic!("blocks answers blocks");
        };
        let stands = rows.items.iter().find(|row| row.id == block).unwrap();
        self.edits(BlockEdit::EditText {
            block,
            rev: stands.rev,
            edits: vec![Splice {
                at: 0,
                delete: 0,
                insert: words.into(),
            }],
        });
    }
}

#[test]
fn a_page_comes_part_by_part_and_an_edit_leaves_the_other_parts_standing() {
    let world = world();
    world.made_by(TECH, PAGE, Place::Shared);
    world.asks(READER).unwrap();
    let to_do = world.to_do(PAGE);
    let in_the_order_they_stand = [
        "page 8",
        "The van leaves at nine.",
        "Pack the [list](https://example.org/list)",
        "Boxes",
        "Thanks",
    ];
    assert_eq!(texts(&to_do), in_the_order_they_stand);
    assert_eq!(to_do.left, 5);

    let came = world.sends(TECH, PAGE, in_korean(&to_do.parts[..2]));
    let some = Translated {
        not_taken: Vec::new(),
        left: 3,
    };
    assert_eq!(came.unwrap(), some);
    assert_eq!(world.stage(), Some(Stage::UnderWay));
    assert_eq!(world.language().whole, None);
    world
        .sends(TECH, PAGE, in_korean(&to_do.parts[2..]))
        .unwrap();
    assert!(matches!(world.stage(), Some(Stage::Over { .. })));
    let whole = world.language();
    assert_eq!((whole.left, whole.whole), (0, Some(5_000)));

    let changed = to_do.parts[1].block;
    world.types_before(changed, "Today: ");
    let again = world.to_do(PAGE);
    assert_eq!(texts(&again), ["Today: The van leaves at nine."]);
    let before = again.parts[0].before.as_deref();
    assert_eq!(before, Some("The van leaves at nine. 입니다"));
    for block in world.in_korean() {
        assert_eq!(block.words.is_none(), block.block == changed, "{block:?}");
        assert_eq!(block.by, TECH);
    }
    let language = world.language();
    assert_eq!((language.left, language.whole), (1, Some(5_000)));
}

#[test]
fn whoever_made_the_page_is_given_it_by_the_reader_and_asked_only_once_while_at_it() {
    let world = world();
    world.made_by(TECH, PAGE, Place::Shared);
    assert_eq!(world.asks(READER).unwrap(), Some(TECH));
    let (told, given) = world.tells();
    let [first] = told.as_slice() else {
        panic!("one ask is one notice: {told:?}");
    };
    assert_eq!(first.author, None, "pages' own, or nobody hears of it");
    assert_eq!(first.at.resource.id, "8.ko");
    let [given] = given.as_slice() else {
        panic!("one ask is given once: {given:?}");
    };
    assert_eq!(given.object.id(), first.at.resource.id);
    assert_eq!(given.actor, Actor::Account(READER));
    let to = given.relations.iter();
    let to: Vec<_> = to.map(|to| (to.recipient, to.reason.clone())).collect();
    assert_eq!(to, [(TECH, Reason::Assignment)]);
    let Said::Notice { notice, .. } = &first.said else {
        panic!("{first:?}");
    };
    assert_eq!(notice.concerns, [TECH]);

    world.agents.borrow_mut().at_work = vec![TECH];
    assert_eq!(world.asks(ORTHORY).unwrap(), Some(TECH));
    assert!(world.notices().is_empty(), "it is at it already");

    world.agents.borrow_mut().at_work = Vec::new();
    world.asks(ORTHORY).unwrap();
    let again = world.notices();
    assert_eq!(again.len(), 1, "it stopped with parts left");
    assert_ne!(again[0].message_id, first.message_id);
}

#[test]
fn an_edit_after_it_was_whole_is_asked_for_again_though_the_agent_still_ends_its_turn() {
    let world = world();
    world.made_by(TECH, PAGE, Place::Shared);
    world.asks(READER).unwrap();
    let parts = world.to_do(PAGE).parts;
    world.notices();
    world.sends(TECH, PAGE, in_korean(&parts)).unwrap();
    let (_, given) = world.tells();
    let [over] = given.as_slice() else {
        panic!("it is taken off the agent once: {given:?}");
    };
    assert!(over.relations.is_empty());
    world.agents.borrow_mut().at_work = vec![TECH];
    assert_eq!(world.asks(READER).unwrap(), None, "nothing is left");
    assert!(world.notices().is_empty());
    world.types_before(parts[1].block, "Today: ");
    assert_eq!(world.asks(READER).unwrap(), Some(TECH));
    assert_eq!(world.notices().len(), 1);
}

#[test]
fn a_persons_page_goes_to_the_first_agent_that_answers_the_reader_and_to_nobody_where_none_does() {
    let world = world();
    world.made_by(ORTHORY, PAGE, Place::Shared);
    assert_eq!(world.asks(READER).unwrap(), Some(TECH));
    world.notices();
    assert_eq!(world.asks(TECH).unwrap(), Some(TECH));
    assert!(
        world.notices().is_empty(),
        "whoever asks itself needs no notice"
    );
    world.agents.borrow_mut().answers = Vec::new();
    let refused = world.asks(READER).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
}

#[test]
fn a_part_that_lost_a_link_or_was_read_before_an_edit_is_named_and_the_others_stand() {
    let world = world();
    world.made_by(TECH, PAGE, Place::Shared);
    let parts = world.to_do(PAGE).parts;
    let mut sent = in_korean(&parts);
    sent[1].of = "00000000".into();
    sent[2].text = Some("목록을 챙기세요".into());
    sent[3].text = Some(" ".into());
    sent[4].text = None;
    sent.push(TranslatedPart {
        block: 99,
        of: "00000000".into(),
        text: None,
    });
    let came = world.sends(TECH, PAGE, sent).unwrap();
    let named: Vec<BlockId> = came.not_taken.iter().map(|part| part.block).collect();
    let refused = [parts[1].block, parts[2].block, parts[3].block, 99];
    assert_eq!(named, refused);
    let lost = &came.not_taken[1].why;
    assert!(lost.contains("https://example.org/list"), "{lost}");
    assert_eq!(came.left, 3);
    let same_there = world.in_korean().into_iter().last().unwrap();
    assert_eq!(same_there.words.unwrap().text, "Thanks");
}

#[test]
fn it_is_talked_about_while_it_is_made_and_no_longer() {
    let world = world();
    world.made_by(TECH, PAGE, Place::Shared);
    assert_eq!(world.talked_about(), None);
    assert_eq!(world.stage(), None);
    world.asks(READER).unwrap();
    let access = world.talked_about().unwrap();
    assert_eq!(access.posting, Posting::Anyone);
    assert_eq!(access.hearing.unwrap().owner, Some(TECH));
    let parts = world.to_do(PAGE).parts;
    world.sends(TECH, PAGE, in_korean(&parts)).unwrap();
    assert_eq!(world.talked_about().unwrap().posting, Posting::Closed);
}

#[test]
fn what_was_kept_of_a_block_goes_with_it_once_the_rest_is_whole() {
    let world = world();
    world.made_by(TECH, PAGE, Place::Shared);
    let parts = world.to_do(PAGE).parts;
    world.sends(TECH, PAGE, in_korean(&parts)).unwrap();
    let last = parts[4].block;
    world.edits(BlockEdit::Remove { block: last });
    world.types_before(parts[1].block, "Today: ");
    let parts = world.to_do(PAGE).parts;
    world.sends(TECH, PAGE, in_korean(&parts)).unwrap();
    let ctx = world.host.query(by(READER));
    let of_the_page = TRANSLATED.prefix_of(&(PAGE, korean()));
    let kept = TRANSLATED.scan(&ctx, of_the_page).unwrap();
    assert!(kept.iter().all(|((_, _, block), _)| *block != last));
    assert_eq!(kept.len(), 4);
}

#[test]
fn a_home_page_is_put_into_a_language_by_its_owner_and_by_the_agent_asked_for_it() {
    let world = world();
    world.made_by(ORTHORY, PAGE, Place::Home(ORTHORY));
    let parts = world.to_do(PAGE).parts;
    let refused = world.sends(TECH, PAGE, in_korean(&parts)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    world.sends(ORTHORY, PAGE, in_korean(&parts[..1])).unwrap();
    world.asks(READER).unwrap();
    let came = world.sends(TECH, PAGE, in_korean(&parts)).unwrap();
    assert_eq!(came.left, 0);
}

#[test]
fn a_page_in_a_personal_folder_is_asked_of_nobody_and_its_owner_alone_puts_it_into_a_language() {
    let world = world();
    world.made_by(ORTHORY, KEPT, Place::Shared);
    told(&world.host, KEPT).unwrap();
    let asked = Op::AskTranslation {
        page: KEPT,
        language: korean(),
    };
    assert!(world.does(ORTHORY, asked).is_err());
    let parts = world.to_do(KEPT).parts;
    assert!(world.sends(TECH, KEPT, in_korean(&parts)).is_err());
    let came = world.sends(ORTHORY, KEPT, in_korean(&parts)).unwrap();
    assert_eq!(came.left, 0);
    let translated = Query::Translated {
        page: KEPT,
        language: korean(),
        list: PageRequest::every(),
    };
    assert!(world.reads(TECH, translated).is_err());
}

#[test]
fn a_language_nobody_knows_is_refused_with_what_one_looks_like() {
    let world = world();
    world.made_by(TECH, PAGE, Place::Shared);
    let asked = Op::AskTranslation {
        page: PAGE,
        language: "Korean".into(),
    };
    let refused = world.does(READER, asked).unwrap_err();
    assert!(refused.message.contains("pt-BR"), "{refused:?}");
}
