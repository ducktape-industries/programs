//! A page asked for in another language, with pages and harness as they run beside each other: the
//! agent pages gives it to hears of it, whomever it answers and however many conversations it keeps.
use super::schedule::codes_listed;
use super::single_conversation::single;
use super::*;
use crate::schema::tests::{packed, tooled};

const PAGE: ::pages::PageId = 8;

fn beside_pages() -> World {
    let roles = ::program::MockHost::roles_with(abi::role::CROSSPOND, "crosspond");
    let roles = ::program::MockHost::roles_and(roles, agents_trait::NAME, PROGRAM);
    let mut world = world_founded(PROGRAM, roles);
    world.chain.seat::<super::listen::Heard>("crosspond");
    let its_code = vec![(::pages::PROGRAM, packed::<::pages::Pages>())];
    codes_listed(&mut world, PROGRAM, tooled::<files::Files>(), its_code);
    world.chain.seat::<::pages::Pages>(::pages::PROGRAM);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: ::pages::PROGRAM.into(),
    };
    let register = abi::kernel::Ask::Identity(register);
    world.chain.kernel(identity::PROGRAM, register).unwrap();
    world.chain.init(::pages::PROGRAM, &()).unwrap();
    let page = ::pages::Op::CreatePage {
        page: PAGE,
        place: ::pages::Place::Shared,
        parent: None,
        title: "The van".into(),
    };
    does(&world, ADA, &page);
    writes(&world, 1, "It leaves at nine.");
    world
}

fn does(world: &World, key: &[u8], op: &::pages::Op) -> Vec<u8> {
    let chain = &world.chain;
    chain.submit(signed(key), ::pages::PROGRAM, op).unwrap()
}

fn writes(world: &World, tag: u64, text: &str) {
    let write = ::pages::Op::WriteMarkdown {
        page: PAGE,
        parent: None,
        after: None,
        tag,
        text: text.into(),
    };
    does(world, ADA, &write);
}

fn korean() -> String {
    "ko".to_owned()
}

fn asks(world: &World) -> Option<AccountNumber> {
    let ask = ::pages::Op::AskTranslation {
        page: PAGE,
        language: korean(),
    };
    abi::decode(&does(world, ADA, &ask)).unwrap()
}

fn puts_all_of_it(world: &World) {
    let asked = ::pages::Query::ToTranslate {
        page: PAGE,
        language: korean(),
    };
    let said = world.chain.query(::pages::PROGRAM, &asked).unwrap();
    let ::pages::Reply::ToTranslate(to_do) = said else {
        panic!("pages answers what is left to put")
    };
    let parts = to_do.parts.into_iter().map(|part| ::pages::TranslatedPart {
        block: part.block,
        of: part.of,
        text: Some("아홉 시에 떠납니다.".into()),
    });
    let translate = ::pages::Op::Translate {
        page: PAGE,
        language: korean(),
        parts: parts.collect(),
    };
    let said = does(world, &key_of(world.agent), &translate);
    let came: ::pages::Translated = abi::decode(&said).unwrap();
    assert_eq!((came.left, came.not_taken.len()), (0, 0));
}

fn heard(world: &World, thread: u64) -> Vec<String> {
    let chain = &world.chain;
    let bodies = frames(chain, thread).into_iter().chain(held(chain, thread));
    let heard = bodies.filter(|body| body.heard_input());
    heard.map(|body| body.text()).collect()
}

fn told_what_to_do(heard: &[String]) -> usize {
    let what = |text: &&String| text.contains("to_translate");
    heard.iter().filter(what).count()
}

fn ends_its_turn(world: &World) {
    let said = json!([{ "type": "text", "text": "Done." }]);
    model_says(&world.chain, said, "end_turn");
}

fn open_ones(world: &World) -> Vec<u64> {
    let threads = world.threads().into_iter();
    let open = threads.filter(|row| !row.closed);
    open.map(|row| row.id).collect()
}

#[test]
fn the_agent_given_a_page_works_in_a_conversation_of_its_own_until_all_of_it_is_put() {
    for answers_its_manager_only in [false, true] {
        let world = beside_pages();
        let chain = &world.chain;
        if answers_its_manager_only {
            manager_only(&world);
        }
        assert_eq!(asks(&world), Some(world.agent));
        let [first] = open_ones(&world).try_into().unwrap();
        chain.at(2, 0);
        learn(chain, Some(WINDOW));
        let told = heard(&world, first);
        assert_eq!(told_what_to_do(&told), 1, "{told:?}");
        assert!(told.iter().any(|text| text.contains("given to you")));
        assert!(held(chain, first).is_empty(), "one turn has both");

        assert_eq!(asks(&world), Some(world.agent));
        assert_eq!(heard(&world, first), told, "it is at it already");

        puts_all_of_it(&world);
        assert!(thread_row(chain, first).closed, "nothing is left to do");

        chain.at(3, 0);
        writes(&world, 2, "It comes back at ten.");
        assert_eq!(asks(&world), Some(world.agent));
        let [again] = open_ones(&world).try_into().unwrap();
        assert_ne!(again, first);
        let told = heard(&world, again);
        assert_eq!(told_what_to_do(&told), 1, "{told:?}");
    }
}

#[test]
fn an_agent_that_keeps_one_conversation_is_told_what_to_do_there() {
    let world = beside_pages();
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &single(&scout()));
    let main = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    ends_its_turn(&world);
    assert_eq!(asks(&world), Some(world.agent));
    assert_eq!(open_ones(&world), [main]);
    let told = heard(&world, main);
    assert_eq!(told_what_to_do(&told), 1, "{told:?}");
}
